//! Tests for file walker and classification.

#[cfg(test)]
mod tests {
    use super::super::ignore::WorkspaceIgnore;
    use super::super::walker::{DiscoveryDiagnostic, discover_and_classify, probe_entry};
    use architecture_domain::IndexingConfig;
    use architecture_domain::workspace::FileClassification;
    use std::fs;
    use std::path::{Path, PathBuf};
    use tempfile::{TempDir, tempdir};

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

    /// Fixture-based test for the `ignored-files` fixture.
    ///
    /// This test exercises the ignore precedence chain through the walker.
    /// The walker's WalkBuilder handles .gitignore internally (files are skipped
    /// and not reported as diagnostics). The .ignore, .archide.ignore, and custom
    /// patterns are checked by WorkspaceIgnore and reported as DiscoveryDiagnostic::Excluded.
    /// The fixture's .gitignore excludes `/target`, `local-config.toml`, and `test-output/`;
    /// its .ignore excludes `build/` and `*.tmp`; its .archide.ignore excludes `*.archide-ignore.rs`.
    ///
    /// The test asserts that files matching .ignore and .archide.ignore are excluded
    /// and reported as diagnostics, exercising the middle layer (.ignore) of the
    /// documented precedence chain for the first time.
    #[test]
    fn test_fixture_ignored_files_ignore_precedence() {
        let fixture_root =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/ignored-files");
        assert!(
            fixture_root.exists(),
            "fixture not found at {:?}",
            fixture_root
        );

        let config = IndexingConfig::default();
        let mut ignore = WorkspaceIgnore::new(&fixture_root).unwrap();
        let discovery = discover_and_classify(&fixture_root, &config, &mut ignore).unwrap();

        // Files that should be discovered (not ignored)
        let discovered_paths: Vec<_> = discovery
            .files
            .iter()
            .map(|file| file.relative_path.clone())
            .collect();

        // src/lib.rs should be discovered as source code
        assert!(
            discovered_paths.iter().any(|p| p == "src/lib.rs"),
            "src/lib.rs should be discovered, got {:?}",
            discovered_paths
        );
        let lib_file = discovery
            .files
            .iter()
            .find(|f| f.relative_path == "src/lib.rs")
            .unwrap();
        assert_eq!(
            lib_file.classification,
            FileClassification::SourceCode,
            "src/lib.rs should be classified as SourceCode"
        );

        // Cargo.toml should be discovered as manifest
        assert!(
            discovered_paths.iter().any(|p| p == "Cargo.toml"),
            "Cargo.toml should be discovered"
        );

        // Ignore config files should be discovered as IgnoreConfiguration
        assert!(
            discovered_paths.iter().any(|p| p == ".gitignore"),
            ".gitignore should be discovered"
        );
        assert!(
            discovered_paths.iter().any(|p| p == ".ignore"),
            ".ignore should be discovered"
        );
        assert!(
            discovered_paths.iter().any(|p| p == ".archide.ignore"),
            ".archide.ignore should be discovered"
        );

        // Files excluded by .gitignore should NOT be discovered (walker handles them)
        assert!(
            !discovered_paths.iter().any(|p| p == "local-config.toml"),
            "local-config.toml should not be discovered (excluded by .gitignore)"
        );
        assert!(
            !discovered_paths.iter().any(|p| p.starts_with("target/")),
            "target/ should not be discovered (excluded by .gitignore)"
        );

        // Files that should be EXCLUDED and reported as diagnostics
        // (these are checked by WorkspaceIgnore: .ignore, .archide.ignore, custom patterns)
        let excluded_paths: Vec<_> = discovery
            .diagnostics
            .iter()
            .filter_map(|d| match d {
                DiscoveryDiagnostic::Excluded {
                    path,
                    is_dir: false,
                } => Some(path.clone()),
                _ => None,
            })
            .collect();

        // build/ignored-by-ignore.tmp excluded by .ignore (middle layer of precedence)
        assert!(
            excluded_paths
                .iter()
                .any(|p| p == "build/ignored-by-ignore.tmp"),
            "build/ignored-by-ignore.tmp should be excluded by .ignore, got {:?}",
            excluded_paths
        );

        // src/ignored-by-archide.archide-ignore.rs excluded by .archide.ignore
        assert!(
            excluded_paths
                .iter()
                .any(|p| p == "src/ignored-by-archide.archide-ignore.rs"),
            "src/ignored-by-archide.archide-ignore.rs should be excluded by .archide.ignore, got {:?}",
            excluded_paths
        );

        // Verify the excluded files are NOT in the discovered files
        assert!(
            !discovered_paths
                .iter()
                .any(|p| p == "build/ignored-by-ignore.tmp")
        );
        assert!(
            !discovered_paths
                .iter()
                .any(|p| p == "src/ignored-by-archide.archide-ignore.rs")
        );

        // target/ is excluded by .gitignore (walker handles it, not reported as diagnostic)
        // Verify it's not discovered
        assert!(
            !discovered_paths.iter().any(|p| p.starts_with("target/")),
            "target/ should not be discovered"
        );
    }

    /// Integration test using the full indexing pipeline on the `ignored-files` fixture.
    ///
    /// This test verifies that the indexing coordinator reports ignored-file exclusions
    /// as `WarningCode::ExcludedByIgnoreRule` warnings (Severity::Info), which is the
    /// public warning code published by the pipeline rather than a private diagnostic.
    ///
    /// Note: Only exclusions from .ignore, .archide.ignore, and custom patterns produce
    /// warnings. The walker's WalkBuilder handles .gitignore internally and those files
    /// are not reported as diagnostics, so they don't generate warnings.
    #[test]
    fn test_fixture_ignored_files_indexing_pipeline_warnings() {
        use crate::indexing_coordinator::IndexingCoordinator;
        use architecture_domain::{IndexingConfig, Severity, WarningCode};

        let fixture_root =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/ignored-files");
        assert!(
            fixture_root.exists(),
            "fixture not found at {:?}",
            fixture_root
        );

        let coordinator = IndexingCoordinator::new();
        let workspace_id = architecture_domain::WorkspaceId::from_path(&fixture_root);
        let config = IndexingConfig::default();

        let session_id = coordinator
            .start_session(workspace_id.clone(), config)
            .unwrap();
        coordinator.run_indexing(&session_id).unwrap();

        let session = coordinator.get_session(&session_id).unwrap().unwrap();
        assert_eq!(
            session.progress.status,
            architecture_domain::IndexingStatus::Completed
        );

        // Collect all ExcludedByIgnoreRule warnings
        let excluded_warnings: Vec<_> = session
            .warnings
            .by_code(WarningCode::ExcludedByIgnoreRule)
            .into_iter()
            .cloned()
            .collect();

        // Should have warnings for files excluded by .ignore, .archide.ignore, custom patterns
        assert!(
            !excluded_warnings.is_empty(),
            "should have ExcludedByIgnoreRule warnings, got {:?}",
            session.warnings.iter().map(|w| w.code).collect::<Vec<_>>()
        );

        // All should be Info severity (expected policy outcome, not an error)
        assert!(
            excluded_warnings
                .iter()
                .all(|w| w.severity == Severity::Info),
            "all ExcludedByIgnoreRule warnings should be Info severity"
        );

        // Check specific files that should be excluded (only .ignore and .archide.ignore layers)
        let excluded_paths: Vec<&str> = excluded_warnings
            .iter()
            .filter_map(|w| w.file_path.as_deref())
            .collect();

        // build/ignored-by-ignore.tmp excluded by .ignore (middle layer of precedence)
        assert!(
            excluded_paths.contains(&"build/ignored-by-ignore.tmp"),
            "build/ignored-by-ignore.tmp should have ExcludedByIgnoreRule warning (exercises .ignore layer), got {:?}",
            excluded_paths
        );

        // src/ignored-by-archide.archide-ignore.rs excluded by .archide.ignore
        assert!(
            excluded_paths.contains(&"src/ignored-by-archide.archide-ignore.rs"),
            "src/ignored-by-archide.archide-ignore.rs should have ExcludedByIgnoreRule warning, got {:?}",
            excluded_paths
        );

        // Files excluded by .gitignore (local-config.toml, target/) do NOT produce warnings
        // because the walker handles them internally and they are not reported as diagnostics
        assert!(
            !excluded_paths.contains(&"local-config.toml"),
            "local-config.toml is excluded by .gitignore (walker internal), no warning expected"
        );
        assert!(
            !excluded_paths.iter().any(|p| p.starts_with("target/")),
            "target/ is excluded by .gitignore (walker internal), no warning expected"
        );

        // The included file should NOT have an exclusion warning
        assert!(
            !excluded_paths.contains(&"src/lib.rs"),
            "src/lib.rs should not be excluded"
        );

        // Exclusions are expected policy outcomes, not errors
        assert_eq!(session.progress.error_count, 0);
    }

    /// Regression test for nested `.ignore` files.
    ///
    /// This test documents the current behavior: `WorkspaceIgnore` only loads
    /// `.ignore` from the workspace root. Nested `.ignore` files in subdirectories
    /// are NOT loaded or respected. This is a consequence of disabling the walker's
    /// built-in `.ignore` reading with `.ignore(false)` in `WalkBuilder`, and
    /// `WorkspaceIgnore` not walking the tree to find additional `.ignore` files.
    ///
    /// If nested `.ignore` support is desired, `WorkspaceIgnore::new` would need
    /// to walk the tree and load every `.ignore` file found, similar to how the
    /// `ignore` crate's `WalkBuilder` does it when `.ignore(true)`.
    #[test]
    fn test_fixture_ignored_files_nested_ignore_not_loaded() {
        let fixture_root =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/ignored-files");
        assert!(
            fixture_root.exists(),
            "fixture not found at {:?}",
            fixture_root
        );

        // Create a temporary copy with a nested .ignore
        let temp_dir = tempdir().unwrap();
        let temp_root = temp_dir.path().join("ignored-files");
        std::fs::create_dir_all(&temp_root).unwrap();

        // Copy the fixture
        for entry in std::fs::read_dir(&fixture_root).unwrap() {
            let entry = entry.unwrap();
            let src = entry.path();
            let dst = temp_root.join(entry.file_name());
            if src.is_dir() {
                copy_dir_all(&src, &dst).unwrap();
            } else {
                std::fs::copy(&src, &dst).unwrap();
            }
        }

        // Add a nested .ignore in src/
        let nested_ignore = temp_root.join("src").join(".ignore");
        std::fs::write(&nested_ignore, "*.nested-ignore.rs\n").unwrap();

        // Add a file that would be ignored by the nested .ignore
        let nested_file = temp_root
            .join("src")
            .join("should-be-ignored.nested-ignore.rs");
        std::fs::write(
            &nested_file,
            "// this should be ignored by nested .ignore\n",
        )
        .unwrap();

        let config = IndexingConfig::default();
        let mut ignore = WorkspaceIgnore::new(&temp_root).unwrap();
        let discovery = discover_and_classify(&temp_root, &config, &mut ignore).unwrap();

        let discovered_paths: Vec<_> = discovery
            .files
            .iter()
            .map(|file| file.relative_path.clone())
            .collect();

        // The nested .ignore is NOT loaded, so the file IS discovered
        // (this documents the current limitation)
        assert!(
            discovered_paths
                .iter()
                .any(|p| p == "src/should-be-ignored.nested-ignore.rs"),
            "nested .ignore is not loaded; file should be discovered, got {:?}",
            discovered_paths
        );

        // The file is NOT excluded by WorkspaceIgnore
        let excluded_paths: Vec<_> = discovery
            .diagnostics
            .iter()
            .filter_map(|d| match d {
                DiscoveryDiagnostic::Excluded {
                    path,
                    is_dir: false,
                } => Some(path.clone()),
                _ => None,
            })
            .collect();
        assert!(
            !excluded_paths
                .iter()
                .any(|p| p == "src/should-be-ignored.nested-ignore.rs"),
            "nested .ignore not loaded; file should not be in excluded, got {:?}",
            excluded_paths
        );
    }

    fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dst)?;
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            let src_path = entry.path();
            let dst_path = dst.join(entry.file_name());
            if src_path.is_dir() {
                copy_dir_all(&src_path, &dst_path)?;
            } else {
                std::fs::copy(&src_path, &dst_path)?;
            }
        }
        Ok(())
    }
}
