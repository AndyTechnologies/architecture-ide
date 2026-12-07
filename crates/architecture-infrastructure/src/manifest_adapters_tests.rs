//! Tests for manifest adapters.

#[cfg(test)]
mod tests {
    use super::super::manifest::{
        CargoManifestAdapter, NpmManifestAdapter, PnpmManifestAdapter, TsConfigManifestAdapter,
    };
    use crate::manifest::register_default_adapters;
    use architecture_domain::ManifestRegistry;
    use architecture_domain::project::ManifestAdapter;
    use std::fs;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn setup_cargo_package() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        let cargo_toml = r#"
[package]
name = "test-package"
version = "0.1.0"
edition = "2021"

[dependencies]
serde = "1.0"
tokio = { version = "1.0", features = ["full"] }

[dev-dependencies]
tempfile = "3.0"

[build-dependencies]
cc = "1.0"
"#;
        fs::write(root.join("Cargo.toml"), cargo_toml).unwrap();

        (temp_dir, root)
    }

    fn setup_cargo_workspace() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        let cargo_toml = r#"
[workspace]
members = ["crates/*"]
resolver = "2"

[workspace.dependencies]
serde = { version = "1.0", features = ["derive"] }
"#;
        fs::write(root.join("Cargo.toml"), cargo_toml).unwrap();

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

        (temp_dir, root)
    }

    fn setup_npm_package() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        let package_json = r#"
{
  "name": "test-npm-package",
  "version": "1.0.0",
  "description": "Test package",
  "main": "index.js",
  "scripts": {
    "test": "jest"
  },
  "dependencies": {
    "lodash": "^4.17.21",
    "axios": "^1.0.0"
  },
  "devDependencies": {
    "jest": "^29.0.0",
    "typescript": "^5.0.0"
  },
  "peerDependencies": {
    "react": "^18.0.0"
  },
  "optionalDependencies": {
    "fsevents": "^2.3.2"
  }
}
"#;
        fs::write(root.join("package.json"), package_json).unwrap();

        (temp_dir, root)
    }

    fn setup_npm_workspace() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        let package_json = r#"
{
  "name": "npm-workspace-root",
  "version": "1.0.0",
  "private": true,
  "workspaces": [
    "packages/*"
  ],
  "devDependencies": {
    "typescript": "^5.0.0"
  }
}
"#;
        fs::write(root.join("package.json"), package_json).unwrap();

        fs::create_dir_all(root.join("packages/pkg1")).unwrap();
        fs::write(
            root.join("packages/pkg1/package.json"),
            r#"
{
  "name": "pkg1",
  "version": "1.0.0",
  "dependencies": {
    "lodash": "^4.17.21"
  }
}
"#,
        )
        .unwrap();

        (temp_dir, root)
    }

    fn setup_tsconfig_with_declarations(tsconfig: &str) -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();
        fs::write(root.join("tsconfig.json"), tsconfig).unwrap();
        (temp_dir, root)
    }

    fn setup_pnpm_workspace_with_declarations(manifest: &str) -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();
        fs::write(root.join("pnpm-workspace.yaml"), manifest).unwrap();
        (temp_dir, root)
    }

    fn setup_pnpm_workspace() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        let pnpm_yaml = r#"
packages:
  - "packages/*"
  - "apps/*"
"#;
        fs::write(root.join("pnpm-workspace.yaml"), pnpm_yaml).unwrap();

        (temp_dir, root)
    }

    fn setup_tsconfig() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().to_path_buf();

        let tsconfig = r#"
{
  "compilerOptions": {
    "target": "ES2020",
    "module": "commonjs",
    "lib": ["ES2020"],
    "baseUrl": ".",
    "paths": {
      "@/*": ["src/*"]
    },
    "strict": true,
    "esModuleInterop": true,
    "skipLibCheck": true,
    "forceConsistentCasingInFileNames": true
  },
  "include": ["src/**/*"],
  "exclude": ["node_modules"]
}
"#;
        fs::write(root.join("tsconfig.json"), tsconfig).unwrap();

        (temp_dir, root)
    }

    #[test]
    fn test_cargo_manifest_adapter_id() {
        let adapter = CargoManifestAdapter::new();
        assert_eq!(ManifestAdapter::id(&adapter), "cargo");
    }

    #[test]
    fn test_cargo_manifest_patterns() {
        let adapter = CargoManifestAdapter::new();
        assert_eq!(
            ManifestAdapter::manifest_patterns(&adapter),
            &["Cargo.toml"]
        );
    }

    #[test]
    fn test_cargo_single_package_detection() {
        let (_temp_dir, root) = setup_cargo_package();
        let adapter = CargoManifestAdapter::new();
        let manifest_path = root.join("Cargo.toml");

        let projects = ManifestAdapter::detect_projects(&adapter, &manifest_path, &root);

        assert_eq!(projects.len(), 1);
        assert_eq!(
            projects[0].kind,
            architecture_domain::ProjectKind::CargoPackage
        );
        assert_eq!(projects[0].name, "test-package");
    }

    #[test]
    fn test_cargo_workspace_detection() {
        let (_temp_dir, root) = setup_cargo_workspace();
        let adapter = CargoManifestAdapter::new();
        let manifest_path = root.join("Cargo.toml");

        let projects = ManifestAdapter::detect_projects(&adapter, &manifest_path, &root);

        // Should detect workspace project
        assert_eq!(projects.len(), 1);
        assert_eq!(
            projects[0].kind,
            architecture_domain::ProjectKind::CargoWorkspace
        );
        assert_eq!(projects[0].name, "Cargo Workspace");
    }

    #[test]
    fn test_cargo_package_extraction() {
        let (_temp_dir, root) = setup_cargo_package();
        let adapter = CargoManifestAdapter::new();
        let manifest_path = root.join("Cargo.toml");

        let projects = ManifestAdapter::detect_projects(&adapter, &manifest_path, &root);
        let packages = ManifestAdapter::extract_packages(&adapter, &projects[0]);

        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].name, "test-package");
        assert_eq!(packages[0].version, Some("0.1.0".to_string()));
        assert_eq!(packages[0].ecosystem, "cargo");
    }

    #[test]
    fn test_cargo_dependency_extraction_is_deferred_to_phase_2() {
        let (_temp_dir, root) = setup_cargo_package();
        let adapter = CargoManifestAdapter::new();
        let manifest_path = root.join("Cargo.toml");

        let projects = ManifestAdapter::detect_projects(&adapter, &manifest_path, &root);
        let packages = ManifestAdapter::extract_packages(&adapter, &projects[0]);
        let deps = ManifestAdapter::extract_dependencies(&adapter, &packages[0]);

        // Phase 1 boundary: dependency extraction is documented as Phase 2 work,
        // so adapters intentionally return no dependencies yet.
        assert!(deps.is_empty());
    }

    #[test]
    fn test_npm_manifest_adapter_id() {
        let adapter = NpmManifestAdapter::new();
        assert_eq!(ManifestAdapter::id(&adapter), "npm");
    }

    #[test]
    fn test_npm_manifest_patterns() {
        let adapter = NpmManifestAdapter::new();
        assert_eq!(
            ManifestAdapter::manifest_patterns(&adapter),
            &["package.json"]
        );
    }

    #[test]
    fn test_npm_single_package_detection() {
        let (_temp_dir, root) = setup_npm_package();
        let adapter = NpmManifestAdapter::new();
        let manifest_path = root.join("package.json");

        let projects = ManifestAdapter::detect_projects(&adapter, &manifest_path, &root);

        assert_eq!(projects.len(), 1);
        assert_eq!(
            projects[0].kind,
            architecture_domain::ProjectKind::NpmPackage
        );
        assert_eq!(projects[0].name, "test-npm-package");
    }

    #[test]
    fn test_npm_workspace_detection() {
        let (_temp_dir, root) = setup_npm_workspace();
        let adapter = NpmManifestAdapter::new();
        let manifest_path = root.join("package.json");

        let projects = ManifestAdapter::detect_projects(&adapter, &manifest_path, &root);

        assert_eq!(projects.len(), 1);
        assert_eq!(
            projects[0].kind,
            architecture_domain::ProjectKind::NpmPackage
        );
        assert_eq!(projects[0].name, "npm Workspace");
    }

    #[test]
    fn test_npm_package_extraction() {
        let (_temp_dir, root) = setup_npm_package();
        let adapter = NpmManifestAdapter::new();
        let manifest_path = root.join("package.json");

        let projects = ManifestAdapter::detect_projects(&adapter, &manifest_path, &root);
        let packages = ManifestAdapter::extract_packages(&adapter, &projects[0]);

        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].name, "test-npm-package");
        assert_eq!(packages[0].version, Some("1.0.0".to_string()));
        assert_eq!(packages[0].ecosystem, "npm");
    }

    #[test]
    fn test_npm_dependency_extraction_is_deferred_to_phase_2() {
        let (_temp_dir, root) = setup_npm_package();
        let adapter = NpmManifestAdapter::new();
        let manifest_path = root.join("package.json");

        let projects = ManifestAdapter::detect_projects(&adapter, &manifest_path, &root);
        let packages = ManifestAdapter::extract_packages(&adapter, &projects[0]);
        let deps = ManifestAdapter::extract_dependencies(&adapter, &packages[0]);

        // Phase 1 boundary: dependency extraction is documented as Phase 2 work,
        // so adapters intentionally return no dependencies yet.
        assert!(deps.is_empty());
    }

    #[test]
    fn test_pnpm_manifest_adapter_id() {
        let adapter = PnpmManifestAdapter::new();
        assert_eq!(ManifestAdapter::id(&adapter), "pnpm");
    }

    #[test]
    fn test_pnpm_manifest_patterns() {
        let adapter = PnpmManifestAdapter::new();
        assert_eq!(
            ManifestAdapter::manifest_patterns(&adapter),
            &["pnpm-workspace.yaml"]
        );
    }

    #[test]
    fn test_pnpm_workspace_detection() {
        let (_temp_dir, root) = setup_pnpm_workspace();
        let adapter = PnpmManifestAdapter::new();
        let manifest_path = root.join("pnpm-workspace.yaml");

        let projects = ManifestAdapter::detect_projects(&adapter, &manifest_path, &root);

        assert_eq!(projects.len(), 1);
        assert_eq!(
            projects[0].kind,
            architecture_domain::ProjectKind::PnpmWorkspace
        );
        assert_eq!(projects[0].name, "pnpm Workspace");
    }

    #[test]
    fn test_tsconfig_manifest_adapter_id() {
        let adapter = TsConfigManifestAdapter::new();
        assert_eq!(ManifestAdapter::id(&adapter), "typescript");
    }

    #[test]
    fn test_tsconfig_manifest_patterns() {
        let adapter = TsConfigManifestAdapter::new();
        assert_eq!(
            ManifestAdapter::manifest_patterns(&adapter),
            &["tsconfig.json"]
        );
    }

    #[test]
    fn test_tsconfig_detection() {
        let (_temp_dir, root) = setup_tsconfig();
        let adapter = TsConfigManifestAdapter::new();
        let manifest_path = root.join("tsconfig.json");

        let projects = ManifestAdapter::detect_projects(&adapter, &manifest_path, &root);

        assert_eq!(projects.len(), 1);
        assert_eq!(
            projects[0].kind,
            architecture_domain::ProjectKind::TypeScriptProject
        );
        assert_eq!(projects[0].name, "TypeScript Project");
    }

    #[test]
    fn test_pnpm_workspace_patterns_recorded_as_declared_facts() {
        let (_temp_dir, root) = setup_pnpm_workspace_with_declarations(
            r#"
packages:
  - "packages/*"
  - "apps/*"
  - "!packages/legacy"
"#,
        );
        let adapter = PnpmManifestAdapter::new();
        let manifest_path = root.join("pnpm-workspace.yaml");

        let projects = ManifestAdapter::detect_projects(&adapter, &manifest_path, &root);

        assert_eq!(projects.len(), 1);
        let inputs = &projects[0].manifest_inputs;
        assert_eq!(
            inputs.workspace_patterns,
            vec!["packages/*", "apps/*", "!packages/legacy"]
        );
        assert_eq!(inputs.workspace_includes(), vec!["packages/*", "apps/*"]);
        assert_eq!(inputs.workspace_excludes(), vec!["packages/legacy"]);

        // Phase 1 records declarations only: nothing is expanded on disk and no
        // member packages are resolved.
        assert!(!root.join("packages").exists());
        assert!(!root.join("apps").exists());
        assert!(projects[0].packages.is_empty());
    }

    #[test]
    fn test_pnpm_workspace_without_packages_records_no_patterns() {
        let (_temp_dir, root) = setup_pnpm_workspace_with_declarations("not: [valid");
        let adapter = PnpmManifestAdapter::new();
        let manifest_path = root.join("pnpm-workspace.yaml");

        let projects = ManifestAdapter::detect_projects(&adapter, &manifest_path, &root);

        assert_eq!(projects.len(), 1);
        assert!(
            projects[0].manifest_inputs.workspace_patterns.is_empty(),
            "an unparsable manifest must not invent declared patterns"
        );
    }

    #[test]
    fn test_tsconfig_declared_inputs_recorded() {
        let (_temp_dir, root) = setup_tsconfig_with_declarations(
            r#"
{
  "extends": "./tsconfig.base.json",
  "references": [{ "path": "../shared" }, { "path": "../ui" }],
  "compilerOptions": {
    "baseUrl": ".",
    "paths": {
      "~/*": ["src/*"],
      "@/*": ["src/*"]
    }
  }
}
"#,
        );
        let adapter = TsConfigManifestAdapter::new();
        let manifest_path = root.join("tsconfig.json");

        let projects = ManifestAdapter::detect_projects(&adapter, &manifest_path, &root);

        assert_eq!(projects.len(), 1);
        let inputs = &projects[0].manifest_inputs;
        assert_eq!(inputs.extends, vec!["./tsconfig.base.json"]);
        assert_eq!(inputs.references, vec!["../shared", "../ui"]);
        assert_eq!(inputs.base_url.as_deref(), Some("."));
        // Path-alias keys are sorted so the recorded facts are deterministic.
        assert_eq!(inputs.path_aliases, vec!["@/*", "~/*"]);
        assert!(inputs.workspace_patterns.is_empty());

        // Declarations are not resolved: the referenced files need not exist.
        assert!(!root.join("tsconfig.base.json").exists());
        assert!(!root.join("../shared").exists());
    }

    #[test]
    fn test_tsconfig_extends_array_recorded() {
        let (_temp_dir, root) =
            setup_tsconfig_with_declarations(r#"{ "extends": ["./a.json", "./b.json"] }"#);
        let adapter = TsConfigManifestAdapter::new();
        let manifest_path = root.join("tsconfig.json");

        let projects = ManifestAdapter::detect_projects(&adapter, &manifest_path, &root);

        assert_eq!(
            projects[0].manifest_inputs.extends,
            vec!["./a.json", "./b.json"]
        );
        assert!(projects[0].manifest_inputs.references.is_empty());
        assert!(projects[0].manifest_inputs.base_url.is_none());
        assert!(projects[0].manifest_inputs.path_aliases.is_empty());
    }

    #[test]
    fn test_manifest_registry() {
        let mut registry = ManifestRegistry::new();
        register_default_adapters(&mut registry);

        // Test finding adapters for known manifest files
        assert!(
            registry
                .find_for_file(&PathBuf::from("Cargo.toml"))
                .is_some()
        );
        assert!(
            registry
                .find_for_file(&PathBuf::from("package.json"))
                .is_some()
        );
        assert!(
            registry
                .find_for_file(&PathBuf::from("pnpm-workspace.yaml"))
                .is_some()
        );
        assert!(
            registry
                .find_for_file(&PathBuf::from("tsconfig.json"))
                .is_some()
        );

        // Test unknown file
        assert!(
            registry
                .find_for_file(&PathBuf::from("unknown.txt"))
                .is_none()
        );
    }

    #[test]
    fn test_manifest_registry_deterministic_order() {
        let mut registry = ManifestRegistry::new();
        register_default_adapters(&mut registry);

        // Iterate multiple times and verify consistent order
        let first: Vec<_> = registry.all().map(ManifestAdapter::id).collect();
        let second: Vec<_> = registry.all().map(ManifestAdapter::id).collect();
        let third: Vec<_> = registry.all().map(ManifestAdapter::id).collect();

        assert_eq!(first, second);
        assert_eq!(second, third);
    }
}
