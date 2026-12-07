//! Tests for workspace discovery infrastructure.

#[cfg(test)]
mod tests {
    use super::super::workspace_discovery::{WorkspaceDiscoveryService, WorkspaceManager};
    use crate::config::GlobalConfig;
    use crate::manifest::register_default_adapters;
    use architecture_domain::ManifestRegistry;
    use std::fs;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn setup_test_workspace() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        // Create a simple Cargo.toml
        let cargo_toml = r#"
[package]
name = "test-package"
version = "0.1.0"
edition = "2021"

[dependencies]
serde = "1.0"
"#;
        fs::write(root.join("Cargo.toml"), cargo_toml).unwrap();

        // Create a source file
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();

        (temp_dir, root)
    }

    fn setup_test_workspace_no_manifest() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        // Create only source files, no manifest
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();
        fs::write(root.join("src/lib.rs"), "pub fn lib() {}").unwrap();

        (temp_dir, root)
    }

    fn setup_test_rust_workspace() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        // Create Cargo workspace
        let workspace_toml = r#"
[workspace]
members = ["crates/*"]

[workspace.dependencies]
serde = { version = "1.0", features = ["derive"] }
"#;
        fs::write(root.join("Cargo.toml"), workspace_toml).unwrap();

        // Create crates
        fs::create_dir_all(root.join("crates/core")).unwrap();
        fs::write(
            root.join("crates/core/Cargo.toml"),
            r#"
[package]
name = "core"
version = "0.1.0"
edition = "2021"

[dependencies]
serde = { workspace = true, features = ["derive"] }
"#,
        )
        .unwrap();
        fs::create_dir_all(root.join("crates/core/src")).unwrap();
        fs::write(root.join("crates/core/src/lib.rs"), "pub fn core() {}").unwrap();

        fs::create_dir_all(root.join("crates/api")).unwrap();
        fs::write(
            root.join("crates/api/Cargo.toml"),
            r#"
[package]
name = "api"
version = "0.1.0"
edition = "2021"

[dependencies]
core = { path = "../core" }
"#,
        )
        .unwrap();
        fs::create_dir_all(root.join("crates/api/src")).unwrap();
        fs::write(root.join("crates/api/src/lib.rs"), "pub fn api() {}").unwrap();

        (temp_dir, root)
    }

    #[test]
    fn test_open_workspace_valid() {
        let (_temp_dir, root) = setup_test_workspace();
        let service = WorkspaceDiscoveryService::new(GlobalConfig::default());

        let workspace = service.open_workspace(root.clone()).unwrap();

        // Name should be the directory name
        let expected_name = root.file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(workspace.name, expected_name);
        assert!(workspace.root_path.exists());
        assert!(workspace.root_path.is_dir());
        assert!(workspace.is_active);
        assert!(workspace.projects.is_empty()); // Not discovered yet
    }

    #[test]
    fn test_open_workspace_nonexistent() {
        let temp_dir = TempDir::new().unwrap();
        let nonexistent = temp_dir.path().join("does-not-exist");
        let service = WorkspaceDiscoveryService::new(GlobalConfig::default());

        let result = service.open_workspace(nonexistent);

        assert!(result.is_err());
    }

    #[test]
    fn test_open_workspace_not_directory() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("not_a_dir.txt");
        fs::write(&file_path, "content").unwrap();

        let service = WorkspaceDiscoveryService::new(GlobalConfig::default());
        let result = service.open_workspace(file_path);

        assert!(result.is_err());
    }

    #[test]
    fn test_discover_projects_cargo_single() {
        let (_temp_dir, root) = setup_test_workspace();
        let service = WorkspaceDiscoveryService::new(GlobalConfig::default());
        let workspace = service.open_workspace(root.clone()).unwrap();

        let mut registry = ManifestRegistry::new();
        register_default_adapters(&mut registry);

        let projects = service.discover_projects(&workspace, &registry).unwrap();

        assert_eq!(projects.len(), 1);
        assert_eq!(
            projects[0].kind,
            architecture_domain::ProjectKind::CargoPackage
        );
        assert_eq!(projects[0].name, "test-package");
        assert!(!projects[0].is_inferred);
    }

    #[test]
    fn test_discover_projects_cargo_workspace() {
        let (_temp_dir, root) = setup_test_rust_workspace();
        let service = WorkspaceDiscoveryService::new(GlobalConfig::default());
        let workspace = service.open_workspace(root.clone()).unwrap();

        let mut registry = ManifestRegistry::new();
        register_default_adapters(&mut registry);

        let projects = service.discover_projects(&workspace, &registry).unwrap();

        // Should find workspace + 2 member packages
        assert_eq!(projects.len(), 3);

        // Find workspace project
        let workspace_proj = projects
            .iter()
            .find(|p| p.kind == architecture_domain::ProjectKind::CargoWorkspace);
        assert!(workspace_proj.is_some());
        assert_eq!(workspace_proj.unwrap().name, "Cargo Workspace");

        // Find member packages
        let member_packages: Vec<_> = projects
            .iter()
            .filter(|p| p.kind == architecture_domain::ProjectKind::CargoPackage)
            .collect();
        assert_eq!(member_packages.len(), 2);
    }

    #[test]
    fn test_discover_projects_inferred() {
        let (_temp_dir, root) = setup_test_workspace_no_manifest();
        let service = WorkspaceDiscoveryService::new(GlobalConfig::default());
        let workspace = service.open_workspace(root.clone()).unwrap();

        let mut registry = ManifestRegistry::new();
        register_default_adapters(&mut registry);

        let projects = service.discover_projects(&workspace, &registry).unwrap();

        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].kind, architecture_domain::ProjectKind::Inferred);
        assert!(projects[0].is_inferred);
        assert!(projects[0].name.contains("inferred"));
    }

    #[test]
    fn test_workspace_manager_multi_workspace() {
        let (_temp_dir1, root1) = setup_test_workspace();
        let (_temp_dir2, root2) = setup_test_workspace_no_manifest();

        let mut manager = WorkspaceManager::new();

        let ws1 = manager.open_workspace(root1.clone()).unwrap();
        let ws2 = manager.open_workspace(root2.clone()).unwrap();

        assert_eq!(manager.list_workspaces().len(), 2);
        let expected_name1 = root1.file_name().unwrap().to_string_lossy().to_string();
        let expected_name2 = root2.file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(manager.get_workspace(&ws1.id).unwrap().name, expected_name1);
        assert_eq!(manager.get_workspace(&ws2.id).unwrap().name, expected_name2);

        // Test active workspace switching
        assert!(manager.get_active_workspace().is_some());
        assert!(manager.set_active_workspace(ws1.id.clone()));
        assert_eq!(manager.get_active_workspace().unwrap().id, ws1.id);

        // Test closing
        assert!(manager.close_workspace(&ws1.id));
        assert_eq!(manager.list_workspaces().len(), 1);
        assert!(manager.get_workspace(&ws1.id).is_none());
    }

    #[test]
    fn test_workspace_id_uniqueness() {
        let (_temp_dir1, root1) = setup_test_workspace();
        let (_temp_dir2, root2) = setup_test_workspace();

        let service = WorkspaceDiscoveryService::new(GlobalConfig::default());
        let ws1 = service.open_workspace(root1.clone()).unwrap();
        let ws2 = service.open_workspace(root2.clone()).unwrap();

        // Different paths should produce different IDs
        assert_ne!(ws1.id, ws2.id);
    }

    #[test]
    fn test_validate_workspace() {
        let (temp_dir, root) = setup_test_workspace();
        let service = WorkspaceDiscoveryService::new(GlobalConfig::default());

        let result = service.validate_workspace(&root);
        assert!(result.is_ok());

        // Test nonexistent
        let result = service.validate_workspace(&temp_dir.path().join("missing"));
        assert!(result.is_err());
    }
}
