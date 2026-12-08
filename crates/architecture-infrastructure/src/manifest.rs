//! Manifest adapter implementations.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use architecture_application::ports::ManifestAdapter;
use architecture_domain::{Package, PackageDependency, Project, ProjectKind, WorkspaceId};

/// Cargo.toml manifest adapter.
pub struct CargoManifestAdapter;

// The four adapters are public API of this crate now that the layer left the
// host, so clippy's `new_without_default` applies to `new`. `Default` builds the
// same value; the codebase's convention (`IgnoreConfig`, `GlobalConfig`) is to
// provide it rather than allow the lint.
impl Default for CargoManifestAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl CargoManifestAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl ManifestAdapter for CargoManifestAdapter {
    fn id(&self) -> &str {
        "cargo"
    }

    fn manifest_patterns(&self) -> &[&str] {
        &["Cargo.toml"]
    }

    fn detect_projects(&self, manifest_path: &Path, workspace_root: &Path) -> Vec<Project> {
        let content = match std::fs::read_to_string(manifest_path) {
            Ok(c) => c,
            Err(_) => return Vec::new(),
        };

        let manifest: toml::Value = match content.parse() {
            Ok(v) => v,
            Err(_) => return Vec::new(),
        };

        let mut projects = Vec::new();

        // Check if it's a workspace
        if manifest.get("workspace").is_some() {
            // This is a Cargo workspace
            let mut project = Project::new(
                WorkspaceId::from_path(workspace_root),
                ProjectKind::CargoWorkspace,
                "Cargo Workspace".to_string(),
                manifest_path
                    .strip_prefix(workspace_root)
                    .unwrap_or(manifest_path)
                    .to_string_lossy()
                    .to_string(),
                ".".to_string(),
                workspace_root.to_string_lossy().to_string(),
                false,
            );

            // Extract workspace members. Non-glob members are discovered as
            // independent manifests by the workspace walker; glob patterns only
            // need to mark the workspace itself as a Rust project.
            if let Some(members_array) = manifest
                .get("workspace")
                .and_then(|workspace| workspace.get("members"))
                .and_then(|members| members.as_array())
            {
                for member in members_array.iter().filter_map(|member| member.as_str()) {
                    if member.contains('*') {
                        project.add_language("rust".to_string());
                    }
                }
            }

            // Check for root package
            if manifest.get("package").is_some() {
                project.kind = ProjectKind::CargoPackage;
            }

            projects.push(project);
        } else if manifest.get("package").is_some() {
            // Single package
            let name = manifest
                .get("package")
                .and_then(|p| p.get("name"))
                .and_then(|n| n.as_str())
                .unwrap_or("unknown");

            let mut project = Project::new(
                WorkspaceId::from_path(workspace_root),
                ProjectKind::CargoPackage,
                name.to_string(),
                manifest_path
                    .strip_prefix(workspace_root)
                    .unwrap_or(manifest_path)
                    .to_string_lossy()
                    .to_string(),
                ".".to_string(),
                workspace_root.to_string_lossy().to_string(),
                false,
            );

            project.add_language("rust".to_string());
            projects.push(project);
        }

        projects
    }

    fn extract_packages(&self, project: &Project) -> Vec<Package> {
        // For Cargo, the project itself is typically a single package
        // unless it's a workspace with multiple members
        let mut packages = Vec::new();

        // Read the manifest from the actual path using workspace_root_path
        let manifest_abs = PathBuf::from(&project.workspace_root_path).join(&project.manifest_path);
        if manifest_abs.exists()
            && let Ok(content) = std::fs::read_to_string(&manifest_abs)
            && let Ok(manifest) = content.parse::<toml::Value>()
            && let Some(package) = manifest.get("package")
        {
            let name = package
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or("unknown");
            let version = package.get("version").and_then(|v| v.as_str());

            let pkg = Package::new(
                project.id.clone(),
                "cargo".to_string(),
                name.to_string(),
                version.map(|s| s.to_string()),
                project.root_path.clone(),
                project.manifest_path.clone(),
                project.kind == ProjectKind::CargoPackage,
            );
            packages.push(pkg);
        }

        packages
    }

    fn extract_dependencies(&self, _package: &Package) -> Vec<PackageDependency> {
        // Simplified - dependency extraction would need workspace_root_path
        Vec::new()
    }
}

/// package.json manifest adapter (npm, yarn workspaces).
pub struct NpmManifestAdapter;

impl Default for NpmManifestAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl NpmManifestAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl ManifestAdapter for NpmManifestAdapter {
    fn id(&self) -> &str {
        "npm"
    }

    fn manifest_patterns(&self) -> &[&str] {
        &["package.json"]
    }

    fn detect_projects(&self, manifest_path: &Path, workspace_root: &Path) -> Vec<Project> {
        let content = match std::fs::read_to_string(manifest_path) {
            Ok(c) => c,
            Err(_) => return Vec::new(),
        };

        let manifest: serde_json::Value = match content.parse() {
            Ok(v) => v,
            Err(_) => return Vec::new(),
        };

        let mut projects = Vec::new();

        // Check if it's a workspace
        if manifest.get("workspaces").is_some() {
            let mut project = Project::new(
                WorkspaceId::from_path(workspace_root),
                ProjectKind::NpmPackage,
                "npm Workspace".to_string(),
                manifest_path
                    .strip_prefix(workspace_root)
                    .unwrap_or(manifest_path)
                    .to_string_lossy()
                    .to_string(),
                ".".to_string(),
                workspace_root.to_string_lossy().to_string(),
                false,
            );

            project.add_language("javascript".to_string());
            project.add_language("typescript".to_string());
            projects.push(project);
        } else if manifest.get("name").is_some() {
            // Single package
            let name = manifest
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or("unknown");

            let mut project = Project::new(
                WorkspaceId::from_path(workspace_root),
                ProjectKind::NpmPackage,
                name.to_string(),
                manifest_path
                    .strip_prefix(workspace_root)
                    .unwrap_or(manifest_path)
                    .to_string_lossy()
                    .to_string(),
                ".".to_string(),
                workspace_root.to_string_lossy().to_string(),
                false,
            );

            project.add_language("javascript".to_string());
            project.add_language("typescript".to_string());
            projects.push(project);
        }

        projects
    }

    fn extract_packages(&self, project: &Project) -> Vec<Package> {
        let mut packages = Vec::new();

        let manifest_abs = PathBuf::from(&project.workspace_root_path).join(&project.manifest_path);
        if manifest_abs.exists()
            && let Ok(content) = std::fs::read_to_string(&manifest_abs)
            && let Ok(manifest) = content.parse::<serde_json::Value>()
            && let Some(name) = manifest.get("name").and_then(|n| n.as_str())
        {
            let version = manifest.get("version").and_then(|v| v.as_str());

            let pkg = Package::new(
                project.id.clone(),
                "npm".to_string(),
                name.to_string(),
                version.map(|s| s.to_string()),
                project.root_path.clone(),
                project.manifest_path.clone(),
                false,
            );
            packages.push(pkg);
        }

        packages
    }

    fn extract_dependencies(&self, _package: &Package) -> Vec<PackageDependency> {
        // Simplified - dependency extraction would need workspace_root_path
        Vec::new()
    }
}

/// pnpm-workspace.yaml manifest adapter.
pub struct PnpmManifestAdapter;

impl Default for PnpmManifestAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl PnpmManifestAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl ManifestAdapter for PnpmManifestAdapter {
    fn id(&self) -> &str {
        "pnpm"
    }

    fn manifest_patterns(&self) -> &[&str] {
        &["pnpm-workspace.yaml"]
    }

    fn detect_projects(&self, manifest_path: &Path, workspace_root: &Path) -> Vec<Project> {
        let content = match std::fs::read_to_string(manifest_path) {
            Ok(c) => c,
            Err(_) => return Vec::new(),
        };

        // `pnpm-workspace.yaml` declares the workspace member patterns. Phase 1
        // records those declarations verbatim: no glob expansion on disk and no
        // member resolution (both are Phase 2 work). A manifest that does not
        // parse still marks the workspace, but records no patterns.
        let workspace_patterns = match serde_yaml::from_str::<serde_yaml::Value>(&content) {
            Ok(manifest) => manifest
                .get("packages")
                .and_then(|packages| packages.as_sequence())
                .map(|packages| {
                    packages
                        .iter()
                        .filter_map(|pattern| pattern.as_str())
                        .map(|pattern| pattern.to_string())
                        .collect()
                })
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        };

        let mut projects = Vec::new();

        let mut project = Project::new(
            WorkspaceId::from_path(workspace_root),
            ProjectKind::PnpmWorkspace,
            "pnpm Workspace".to_string(),
            manifest_path
                .strip_prefix(workspace_root)
                .unwrap_or(manifest_path)
                .to_string_lossy()
                .to_string(),
            ".".to_string(),
            workspace_root.to_string_lossy().to_string(),
            false,
        );

        project.manifest_inputs.workspace_patterns = workspace_patterns;
        project.add_language("javascript".to_string());
        project.add_language("typescript".to_string());
        projects.push(project);

        projects
    }

    fn extract_packages(&self, _project: &Project) -> Vec<Package> {
        // pnpm-workspace.yaml doesn't define packages directly
        // Packages are defined in individual package.json files
        Vec::new()
    }

    fn extract_dependencies(&self, _package: &Package) -> Vec<PackageDependency> {
        Vec::new()
    }
}

/// tsconfig.json manifest adapter.
pub struct TsConfigManifestAdapter;

impl Default for TsConfigManifestAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl TsConfigManifestAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl ManifestAdapter for TsConfigManifestAdapter {
    fn id(&self) -> &str {
        "typescript"
    }

    fn manifest_patterns(&self) -> &[&str] {
        &["tsconfig.json"]
    }

    fn detect_projects(&self, manifest_path: &Path, workspace_root: &Path) -> Vec<Project> {
        let content = match std::fs::read_to_string(manifest_path) {
            Ok(c) => c,
            Err(_) => return Vec::new(),
        };

        // `tsconfig.json` declares which other configurations it extends, which
        // projects it references, and the base URL and path-alias keys it relies
        // on. Phase 1 records those declarations verbatim: no alias resolution,
        // no path resolution and no compiler execution.
        let declared = content
            .parse::<serde_json::Value>()
            .ok()
            .map(|manifest| tsconfig_inputs(&manifest))
            .unwrap_or_default();

        let mut projects = Vec::new();

        let mut project = Project::new(
            WorkspaceId::from_path(workspace_root),
            ProjectKind::TypeScriptProject,
            "TypeScript Project".to_string(),
            manifest_path
                .strip_prefix(workspace_root)
                .unwrap_or(manifest_path)
                .to_string_lossy()
                .to_string(),
            ".".to_string(),
            workspace_root.to_string_lossy().to_string(),
            false,
        );

        project.manifest_inputs = declared;
        project.add_language("typescript".to_string());
        projects.push(project);

        projects
    }

    fn extract_packages(&self, _project: &Project) -> Vec<Package> {
        Vec::new()
    }

    fn extract_dependencies(&self, _package: &Package) -> Vec<PackageDependency> {
        Vec::new()
    }
}

/// Registry of manifest adapters, keyed by the identifier each adapter reports.
///
/// A runtime container, not a value object: it owns `Box<dyn ManifestAdapter>` and can
/// never be encoded, compared or snapshotted, which is why it lives in the adapter
/// layer and not in the domain (DR-002). `BTreeMap` keeps iteration deterministic, so
/// the same adapters are tried in the same order on every run.
#[derive(Default)]
pub struct ManifestRegistry {
    adapters: BTreeMap<String, Box<dyn ManifestAdapter>>,
}

impl ManifestRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, adapter: Box<dyn ManifestAdapter>) {
        self.adapters.insert(adapter.id().to_string(), adapter);
    }

    #[allow(
        dead_code,
        reason = "registry lookup is exercised by tests and diagnostics"
    )]
    pub fn get(&self, id: &str) -> Option<&dyn ManifestAdapter> {
        self.adapters.get(id).map(|b| b.as_ref())
    }

    pub fn find_for_file(&self, path: &Path) -> Option<&dyn ManifestAdapter> {
        for adapter in self.adapters.values() {
            for pattern in adapter.manifest_patterns() {
                if path.ends_with(pattern) {
                    return Some(adapter.as_ref());
                }
            }
        }
        None
    }

    pub fn all(&self) -> impl Iterator<Item = &dyn ManifestAdapter> {
        self.adapters.values().map(|b| b.as_ref())
    }
}

/// Register all built-in manifest adapters.
pub fn register_default_adapters(registry: &mut ManifestRegistry) {
    registry.register(Box::new(CargoManifestAdapter::new()));
    registry.register(Box::new(NpmManifestAdapter::new()));
    registry.register(Box::new(PnpmManifestAdapter::new()));
    registry.register(Box::new(TsConfigManifestAdapter::new()));
}

/// Typed `tsconfig.json` declarations Phase 1 records.
fn tsconfig_inputs(manifest: &serde_json::Value) -> architecture_domain::ManifestInputs {
    let extends = match manifest.get("extends") {
        Some(serde_json::Value::String(extends)) => vec![extends.clone()],
        Some(serde_json::Value::Array(entries)) => entries
            .iter()
            .filter_map(|entry| entry.as_str())
            .map(|entry| entry.to_string())
            .collect(),
        _ => Vec::new(),
    };

    let references = manifest
        .get("references")
        .and_then(|references| references.as_array())
        .map(|references| {
            references
                .iter()
                .filter_map(|reference| reference.get("path"))
                .filter_map(|path| path.as_str())
                .map(|path| path.to_string())
                .collect()
        })
        .unwrap_or_default();

    let compiler_options = manifest.get("compilerOptions");
    let base_url = compiler_options
        .and_then(|options| options.get("baseUrl"))
        .and_then(|base_url| base_url.as_str())
        .map(|base_url| base_url.to_string());

    let mut path_aliases: Vec<String> = compiler_options
        .and_then(|options| options.get("paths"))
        .and_then(|paths| paths.as_object())
        .map(|paths| paths.keys().cloned().collect())
        .unwrap_or_default();
    // JSON object order is not a deterministic input; sort the declared keys.
    path_aliases.sort();

    architecture_domain::ManifestInputs {
        workspace_patterns: Vec::new(),
        extends,
        references,
        base_url,
        path_aliases,
    }
}
