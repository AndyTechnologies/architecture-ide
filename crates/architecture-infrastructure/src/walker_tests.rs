//! Tests for file walker and classification.

#[cfg(test)]
mod tests {
    use super::super::ignore::WorkspaceIgnore;
    use super::super::walker::{DiscoveryDiagnostic, discover_and_classify, probe_entry};
    use architecture_domain::IndexingConfig;
    use architecture_domain::workspace::FileClassification;
    use std::fs;
    use std::path::{Path, PathBuf};
    use tempfile::TempDir;

    fn setup_test_workspace() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();
        fs::write(root.join("src/lib.rs"), "pub fn lib() {}").unwrap();

        fs::create_dir_all(root.join("tests")).unwrap();
        fs::write(
            root.join("tests/integration_test.rs"),
            "#[test] fn test() {}",
        )
        .unwrap();

        fs::create_dir_all(root.join("config")).unwrap();
        fs::write(root.join("config/settings.toml"), "[app]\nname = \"test\"").unwrap();
        fs::write(root.join("config/schema.json"), "{}").unwrap();

        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"test\"\nversion = \"0.1.0\"\nedition = \"2021\"",
        )
        .unwrap();
        fs::write(root.join("README.md"), "# Test Project").unwrap();

        fs::write(root.join("binary.dat"), [0xFF, 0xFE, 0xFD, 0xFC]).unwrap();

        fs::write(root.join(".gitignore"), "/target\n*.log\n").unwrap();

        fs::create_dir_all(root.join("target/debug")).unwrap();
        fs::write(root.join("target/debug/test.o"), "binary").unwrap();

        (temp_dir, root)
    }

    fn setup_workspace_with_gitignore() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        fs::write(root.join(".gitignore"), "/build\n*.tmp\n").unwrap();

        fs::create_dir_all(root.join("build")).unwrap();
        fs::write(root.join("build/artifact.bin"), "binary").unwrap();
        fs::write(root.join("temp.tmp"), "temporary").unwrap();

        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();

        (temp_dir, root)
    }

    #[test]
    fn test_discover_and_classify_basic() {
        let (_temp_dir, root) = setup_test_workspace();
        let config = IndexingConfig::default();
        let mut ignore = WorkspaceIgnore::new(&root).unwrap();

        let files = discover_and_classify(&root, &config, &mut ignore)
            .unwrap()
            .files;

        let paths: Vec<_> = files
            .iter()
            .map(|file| file.relative_path.clone())
            .collect();

        assert!(paths.iter().any(|path| path == "src/main.rs"));
        assert!(paths.iter().any(|path| path == "src/lib.rs"));
        assert!(paths.iter().any(|path| path == "tests/integration_test.rs"));
        assert!(paths.iter().any(|path| path == "config/settings.toml"));
        assert!(paths.iter().any(|path| path == "config/schema.json"));
        assert!(paths.iter().any(|path| path == "Cargo.toml"));
        assert!(paths.iter().any(|path| path == "README.md"));

        // Files under a `.gitignore` directory pattern are never admitted.
        assert!(!paths.iter().any(|path| path.starts_with("target/")));

        let binary_file = files.iter().find(|file| file.relative_path == "binary.dat");
        assert!(binary_file.is_some());
        assert_eq!(
            binary_file.unwrap().classification,
            FileClassification::Binary
        );
    }

    #[test]
    fn test_classification_source_code() {
        let (_temp_dir, root) = setup_test_workspace();
        let config = IndexingConfig::default();
        let mut ignore = WorkspaceIgnore::new(&root).unwrap();

        let files = discover_and_classify(&root, &config, &mut ignore)
            .unwrap()
            .files;

        for file in &files {
            if file.relative_path.ends_with(".rs") {
                assert_eq!(file.classification, FileClassification::SourceCode);
            }
        }
    }

    #[test]
    fn test_classification_manifest() {
        let (_temp_dir, root) = setup_test_workspace();
        let config = IndexingConfig::default();
        let mut ignore = WorkspaceIgnore::new(&root).unwrap();

        let files = discover_and_classify(&root, &config, &mut ignore)
            .unwrap()
            .files;

        let cargo = files.iter().find(|file| file.relative_path == "Cargo.toml");
        assert!(cargo.is_some());
        assert_eq!(cargo.unwrap().classification, FileClassification::Manifest);
    }

    #[test]
    fn test_classification_project_config() {
        let (_temp_dir, root) = setup_test_workspace();
        let config = IndexingConfig::default();
        let mut ignore = WorkspaceIgnore::new(&root).unwrap();

        let files = discover_and_classify(&root, &config, &mut ignore)
            .unwrap()
            .files;

        let settings = files
            .iter()
            .find(|file| file.relative_path == "config/settings.toml");
        assert!(settings.is_some());
        assert_eq!(
            settings.unwrap().classification,
            FileClassification::ProjectConfiguration
        );

        let schema = files
            .iter()
            .find(|file| file.relative_path == "config/schema.json");
        assert!(schema.is_some());
        assert_eq!(
            schema.unwrap().classification,
            FileClassification::ProjectConfiguration
        );
    }

    #[test]
    fn test_classification_other_text() {
        let (_temp_dir, root) = setup_test_workspace();
        let config = IndexingConfig::default();
        let mut ignore = WorkspaceIgnore::new(&root).unwrap();

        let files = discover_and_classify(&root, &config, &mut ignore)
            .unwrap()
            .files;

        let readme = files.iter().find(|file| file.relative_path == "README.md");
        assert!(readme.is_some());
        assert_eq!(
            readme.unwrap().classification,
            FileClassification::OtherText
        );
    }

    #[test]
    fn test_gitignore_respected() {
        let (_temp_dir, root) = setup_workspace_with_gitignore();
        let config = IndexingConfig::default();
        let mut ignore = WorkspaceIgnore::new(&root).unwrap();

        // Directory patterns also exclude their parents' contents.
        assert!(ignore.is_ignored(Path::new("build"), true));
        assert!(ignore.is_ignored(Path::new("build/artifact.bin"), false));
        assert!(ignore.is_ignored(Path::new("temp.tmp"), false));
        assert!(!ignore.is_ignored(Path::new("src/main.rs"), false));

        let files = discover_and_classify(&root, &config, &mut ignore)
            .unwrap()
            .files;
        let paths: Vec<_> = files
            .iter()
            .map(|file| file.relative_path.clone())
            .collect();

        assert!(!paths.iter().any(|path| path.starts_with("build/")));
        assert!(!paths.iter().any(|path| path == "temp.tmp"));
        assert!(paths.iter().any(|path| path == "src/main.rs"));
    }

    #[test]
    fn test_archide_ignore_created_once_without_overwrite() {
        let (_temp_dir, root) = setup_test_workspace();
        let archide_ignore = root.join(".archide.ignore");

        assert!(!archide_ignore.exists());
        drop(WorkspaceIgnore::new(&root).unwrap());
        assert!(archide_ignore.exists());

        // User edits are preserved: opening the workspace again must not
        // regenerate the file.
        let custom = "# custom rules\n*.custom\n";
        fs::write(&archide_ignore, custom).unwrap();
        let ignore = WorkspaceIgnore::new(&root).unwrap();
        drop(ignore);

        assert_eq!(fs::read_to_string(&archide_ignore).unwrap(), custom);
    }

    #[test]
    fn test_oversized_file_classification() {
        let (_temp_dir, root) = setup_test_workspace();
        let config = IndexingConfig {
            max_file_size: 10,
            ..IndexingConfig::default()
        };
        let mut ignore = WorkspaceIgnore::new(&root).unwrap();

        let files = discover_and_classify(&root, &config, &mut ignore)
            .unwrap()
            .files;

        let cargo = files.iter().find(|file| file.relative_path == "Cargo.toml");
        assert!(cargo.is_some());
        assert_eq!(cargo.unwrap().classification, FileClassification::Oversized);
    }

    #[test]
    fn test_symlink_not_followed_by_default() {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        fs::write(root.join("real_file.rs"), "fn main() {}").unwrap();

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(root.join("real_file.rs"), root.join("link_file.rs")).unwrap();
        }

        let config = IndexingConfig::default();
        let mut ignore = WorkspaceIgnore::new(&root).unwrap();
        let files = discover_and_classify(&root, &config, &mut ignore)
            .unwrap()
            .files;
        let paths: Vec<_> = files
            .iter()
            .map(|file| file.relative_path.clone())
            .collect();

        assert!(paths.iter().any(|path| path == "real_file.rs"));
        assert_eq!(
            paths.iter().filter(|path| *path == "real_file.rs").count(),
            1
        );

        #[cfg(unix)]
        {
            // The symlink itself is not admitted as a regular file because links
            // are not followed by default.
            assert!(!paths.iter().any(|path| path == "link_file.rs"));
        }
    }

    #[test]
    fn test_custom_ignore_patterns() {
        let (_temp_dir, root) = setup_test_workspace();
        let config = IndexingConfig {
            custom_ignore_patterns: vec!["*.md".to_string()],
            ..IndexingConfig::default()
        };
        let mut ignore = WorkspaceIgnore::new(&root).unwrap();

        let files = discover_and_classify(&root, &config, &mut ignore)
            .unwrap()
            .files;
        let paths: Vec<_> = files
            .iter()
            .map(|file| file.relative_path.clone())
            .collect();

        assert!(!paths.iter().any(|path| path == "README.md"));
        assert!(paths.iter().any(|path| path == "src/main.rs"));
    }

    #[test]
    fn test_deterministic_ordering() {
        let (_temp_dir, root) = setup_test_workspace();
        let config = IndexingConfig::default();
        let mut ignore = WorkspaceIgnore::new(&root).unwrap();

        let files1 = discover_and_classify(&root, &config, &mut ignore)
            .unwrap()
            .files;
        let files2 = discover_and_classify(&root, &config, &mut ignore)
            .unwrap()
            .files;
        let files3 = discover_and_classify(&root, &config, &mut ignore)
            .unwrap()
            .files;

        let paths1: Vec<_> = files1
            .iter()
            .map(|file| file.relative_path.clone())
            .collect();
        let paths2: Vec<_> = files2
            .iter()
            .map(|file| file.relative_path.clone())
            .collect();
        let paths3: Vec<_> = files3
            .iter()
            .map(|file| file.relative_path.clone())
            .collect();

        assert_eq!(paths1, paths2);
        assert_eq!(paths2, paths3);
    }

    /// A file whose content cannot be read must be classified `Unreadable` and
    /// stay in the inventory with its reason instead of being silently dropped.
    #[cfg(unix)]
    #[test]
    fn test_unreadable_file_is_classified_and_kept() {
        use std::os::unix::fs::PermissionsExt;

        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();
        fs::write(root.join("secret.dat"), "top secret").unwrap();
        fs::write(root.join("readable.txt"), "hello").unwrap();
        fs::write(root.join("src.rs"), "fn main() {}").unwrap();
        fs::set_permissions(root.join("secret.dat"), fs::Permissions::from_mode(0o000)).unwrap();

        // A privileged runner (root) bypasses file permissions, so the fixture
        // cannot express an unreadable file there.
        assert!(
            fs::read(root.join("secret.dat")).is_err(),
            "fixture must be unreadable for this test to be meaningful"
        );

        let config = IndexingConfig::default();
        let mut ignore = WorkspaceIgnore::new(&root).unwrap();
        let files = discover_and_classify(&root, &config, &mut ignore)
            .unwrap()
            .files;

        let entry = files
            .iter()
            .find(|file| file.relative_path == "secret.dat")
            .expect("an unreadable file must stay in the inventory, not be dropped");
        assert_eq!(entry.classification, FileClassification::Unreadable);
        assert!(
            entry.reason.is_some(),
            "the unreadable classification must carry its reason"
        );
        // An unreadable file must never be admitted for hashing.
        assert!(!entry.is_admitted());
    }

    /// A file whose metadata cannot be read is classified instead of dropped.
    #[test]
    fn test_metadata_failure_produces_unreadable_classification() {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();
        let missing = root.join("gone.dat");

        let probe = probe_entry(&missing, Path::new("gone.dat"), 1024);

        assert_eq!(probe.classification, FileClassification::Unreadable);
        assert_eq!(probe.size, 0);
        assert!(
            probe
                .reason
                .as_deref()
                .is_some_and(|reason| reason.contains("metadata unavailable")),
            "unexpected reason: {:?}",
            probe.reason
        );
    }

    /// Ignore-rule exclusions are reported instead of silently disappearing.
    #[test]
    fn test_excluded_entry_reported_as_diagnostic() {
        let (_temp_dir, root) = setup_test_workspace();
        let config = IndexingConfig {
            custom_ignore_patterns: vec!["*.md".to_string()],
            ..IndexingConfig::default()
        };
        let mut ignore = WorkspaceIgnore::new(&root).unwrap();

        let discovery = discover_and_classify(&root, &config, &mut ignore).unwrap();

        assert!(
            discovery.diagnostics.iter().any(|diagnostic| matches!(
                diagnostic,
                DiscoveryDiagnostic::Excluded { path, is_dir: false } if path == "README.md"
            )),
            "expected an exclusion diagnostic for README.md, got {:?}",
            discovery.diagnostics
        );
        assert!(
            !discovery
                .files
                .iter()
                .any(|file| file.relative_path == "README.md")
        );
    }

    /// Symlinks are not followed by default and the skip is reported.
    #[cfg(unix)]
    #[test]
    fn test_symlink_entry_reported_as_not_followed() {
        use std::os::unix::fs::symlink;

        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();
        fs::write(root.join("real_file.rs"), "fn main() {}").unwrap();
        symlink(root.join("real_file.rs"), root.join("link_file.rs")).unwrap();

        let config = IndexingConfig::default();
        let mut ignore = WorkspaceIgnore::new(&root).unwrap();
        let discovery = discover_and_classify(&root, &config, &mut ignore).unwrap();

        assert!(
            discovery.diagnostics.iter().any(|diagnostic| matches!(
                diagnostic,
                DiscoveryDiagnostic::SymlinkNotFollowed { path } if path == "link_file.rs"
            )),
            "expected a symlink diagnostic for link_file.rs, got {:?}",
            discovery.diagnostics
        );
    }
}
