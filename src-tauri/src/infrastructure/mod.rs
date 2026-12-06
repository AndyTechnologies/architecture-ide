//! Infrastructure layer - concrete implementations of domain interfaces.
//!
//! This layer contains implementations that depend on external systems:
//! filesystem, Tree-sitter, SQLite, etc.
//!
//! Phase 1 keeps the concrete implementations in this file so the module tree
//! mirrors the domain layer. Tests live in sibling `*_tests.rs` files and are
//! registered at the bottom of this module.

use crate::domain::{
    ArchitectureGraph, IgnoreConfig, IndexingConfig, ManifestAdapter, ManifestRegistry, Package,
    PackageDependency, Project, ProjectKind, SourceSnapshot, WorkspaceId,
    workspace::FileClassification,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Filesystem operations for workspace discovery.
pub mod filesystem {
    use super::*;

    /// Read file content with size limit - bounded read to prevent loading huge files.
    pub fn read_file_bounded(
        path: &Path,
        max_size: usize,
    ) -> Result<Vec<u8>, crate::error::AppError> {
        use std::fs::File;
        use std::io::{BufReader, Read};

        let file = File::open(path)?;
        let metadata = file.metadata()?;

        if metadata.len() > max_size as u64 {
            return Err(crate::error::AppError::Internal {
                message: format!("file too large: {} > {}", metadata.len(), max_size),
            });
        }

        let mut buffer = Vec::with_capacity(max_size.min(metadata.len() as usize));
        let mut reader = BufReader::new(file.take(max_size as u64));
        reader.read_to_end(&mut buffer)?;

        if buffer.len() > max_size {
            return Err(crate::error::AppError::Internal {
                message: format!("read exceeded max size: {} > {}", buffer.len(), max_size),
            });
        }

        Ok(buffer)
    }

    /// Get file metadata.
    pub fn file_metadata(path: &Path) -> Result<std::fs::Metadata, crate::error::AppError> {
        Ok(std::fs::metadata(path)?)
    }
}

/// Ignore rule handling (.gitignore, .ignore, .archide.ignore).
pub mod ignore {
    use super::*;
    use ::ignore::gitignore::{Gitignore, GitignoreBuilder};
    use std::io::Write;
    use std::sync::Arc;

    /// Combined ignore matcher for a workspace.
    pub struct WorkspaceIgnore {
        root: PathBuf,
        gitignore: Option<Arc<Gitignore>>,
        ignore: Option<Arc<Gitignore>>,
        archide_ignore: Option<Arc<Gitignore>>,
        custom_patterns: Vec<String>,
        custom: Option<Arc<Gitignore>>,
    }

    impl WorkspaceIgnore {
        pub fn new(root: &Path) -> Result<Self, crate::error::AppError> {
            let gitignore = Self::load_file(&root.join(".gitignore"));
            let ignore = Self::load_file(&root.join(".ignore"));
            let archide_ignore = Self::load_or_create_archide_ignore(root)?;
            Ok(Self {
                root: root.to_path_buf(),
                gitignore,
                ignore,
                archide_ignore,
                custom_patterns: Vec::new(),
                custom: None,
            })
        }

        /// Load a gitignore-style file, rooted at its own parent directory.
        fn load_file(path: &Path) -> Option<Arc<Gitignore>> {
            if !path.exists() {
                return None;
            }
            match Gitignore::new(path) {
                (gitignore, None) => Some(Arc::new(gitignore)),
                _ => None,
            }
        }

        /// Create `.archide.ignore` exactly once and never overwrite user edits.
        fn load_or_create_archide_ignore(
            root: &Path,
        ) -> Result<Option<Arc<Gitignore>>, crate::error::AppError> {
            let path = root.join(".archide.ignore");
            if !path.exists() {
                match std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)
                {
                    Ok(mut file) => {
                        file.write_all(crate::domain::DEFAULT_ARCHIDE_IGNORE.as_bytes())?;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(e) => {
                        return Err(crate::error::AppError::Internal {
                            message: format!("Failed to create .archide.ignore: {}", e),
                        });
                    }
                }
            }
            Ok(Self::load_file(&path))
        }

        /// Check if a path should be ignored.
        ///
        /// Parent directories are checked as directories, so directory patterns
        /// such as `/build` also exclude everything below them.
        pub fn is_ignored(&self, path: &Path, is_dir: bool) -> bool {
            if self.check_path_ignored(path, is_dir) {
                return true;
            }

            let mut current = path.parent();
            while let Some(parent) = current {
                if parent.as_os_str().is_empty() {
                    break;
                }
                if self.check_path_ignored(parent, true) {
                    return true;
                }
                current = parent.parent();
            }

            false
        }

        fn check_path_ignored(&self, path: &Path, is_dir: bool) -> bool {
            self.gitignore
                .as_ref()
                .is_some_and(|gitignore| gitignore.matched(path, is_dir).is_ignore())
                || self
                    .ignore
                    .as_ref()
                    .is_some_and(|ignore| ignore.matched(path, is_dir).is_ignore())
                || self
                    .archide_ignore
                    .as_ref()
                    .is_some_and(|archide| archide.matched(path, is_dir).is_ignore())
                || self
                    .custom
                    .as_ref()
                    .is_some_and(|custom| custom.matched(path, is_dir).is_ignore())
        }

        /// Add a raw gitignore-style pattern (for example `*.md`).
        ///
        /// Patterns are compiled relative to the workspace root so custom
        /// patterns follow the same semantics as `.gitignore` entries.
        pub fn add_custom_pattern(
            &mut self,
            pattern: String,
        ) -> Result<(), crate::error::AppError> {
            self.custom_patterns.push(pattern);

            let mut builder = GitignoreBuilder::new(&self.root);
            for pattern in &self.custom_patterns {
                builder.add_line(None, pattern).map_err(|error| {
                    crate::error::AppError::Internal {
                        message: format!("invalid ignore pattern {:?}: {}", pattern, error),
                    }
                })?;
            }
            let matcher = builder
                .build()
                .map_err(|error| crate::error::AppError::Internal {
                    message: format!("invalid ignore pattern: {}", error),
                })?;
            self.custom = Some(Arc::new(matcher));
            Ok(())
        }
    }
}

/// BLAKE3 content hashing.
pub mod hashing {
    use super::*;

    /// Compute BLAKE3 hash of content.
    pub fn hash_content(content: &[u8]) -> [u8; 32] {
        use blake3::Hasher;
        let mut hasher = Hasher::new();
        hasher.update(content);
        *hasher.finalize().as_bytes()
    }

    /// Compute BLAKE3 hash of a file with bounded reading.
    pub fn hash_file(path: &Path, max_size: usize) -> Result<[u8; 32], crate::error::AppError> {
        let content = filesystem::read_file_bounded(path, max_size)?;
        Ok(hash_content(&content))
    }
}

/// Configuration management.
pub mod config {
    use super::*;
    use directories::ProjectDirs;

    /// Global application configuration.
    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    pub struct GlobalConfig {
        pub max_file_size: usize,
        pub default_worker_threads: usize,
        pub enable_incremental_parsing: bool,
        pub cache_directory: Option<PathBuf>,
    }

    impl Default for GlobalConfig {
        fn default() -> Self {
            Self {
                max_file_size: 10 * 1024 * 1024,
                default_worker_threads: 0,
                enable_incremental_parsing: false,
                cache_directory: None,
            }
        }
    }

    impl GlobalConfig {
        pub fn load() -> Result<Self, crate::error::AppError> {
            if let Some(proj_dirs) = ProjectDirs::from("com", "tech", "architecture-ide") {
                let config_path = proj_dirs.config_dir().join("config.ron");
                if config_path.exists() {
                    let content = std::fs::read_to_string(config_path)?;
                    return Ok(ron::from_str(&content)?);
                }
            }
            Ok(Self::default())
        }

        pub fn save(&self) -> Result<(), crate::error::AppError> {
            if let Some(proj_dirs) = ProjectDirs::from("com", "tech", "architecture-ide") {
                std::fs::create_dir_all(proj_dirs.config_dir())?;
                let config_path = proj_dirs.config_dir().join("config.ron");
                let content = ron::to_string(self)?;
                std::fs::write(config_path, content)?;
            }
            Ok(())
        }

        /// Generate a deterministic hash of the effective configuration.
        pub fn hash(&self) -> [u8; 32] {
            use blake3::Hasher;
            let mut hasher = Hasher::new();
            let canonical = ron::to_string(self).unwrap_or_default();
            hasher.update(canonical.as_bytes());
            *hasher.finalize().as_bytes()
        }
    }

    /// Project-specific configuration.
    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
    pub struct ProjectConfig {
        pub ignore: IgnoreConfig,
        pub language_overrides: BTreeMap<String, serde_json::Value>,
    }

    impl ProjectConfig {
        pub fn load(workspace_root: &Path) -> Result<Self, crate::error::AppError> {
            let config_path = workspace_root.join(".architecture-ide").join("config.ron");
            if config_path.exists() {
                let content = std::fs::read_to_string(config_path)?;
                Ok(ron::from_str(&content)?)
            } else {
                Ok(Self::default())
            }
        }

        #[allow(
            dead_code,
            reason = "project config persistence is wired through the application layer"
        )]
        pub fn save(&self, workspace_root: &Path) -> Result<(), crate::error::AppError> {
            let config_dir = workspace_root.join(".architecture-ide");
            std::fs::create_dir_all(&config_dir)?;
            let config_path = config_dir.join("config.ron");
            let content = ron::to_string(self)?;
            std::fs::write(config_path, content)?;
            Ok(())
        }

        /// Generate a deterministic hash of the effective project configuration.
        #[allow(
            dead_code,
            reason = "project config hash feeds snapshot identity in later phases"
        )]
        pub fn hash(&self) -> [u8; 32] {
            use blake3::Hasher;
            let mut hasher = Hasher::new();
            let canonical = ron::to_string(self).unwrap_or_default();
            hasher.update(canonical.as_bytes());
            *hasher.finalize().as_bytes()
        }
    }
}

/// Persistence layer - SQLite graph storage.
#[allow(
    dead_code,
    reason = "Phase 7 persistence scaffolding, not wired in Phase 1"
)]
pub mod persistence {
    use super::*;

    /// Graph database operations.
    pub struct GraphDatabase {
        // Connection pool will be added in Phase 7
    }

    impl GraphDatabase {
        pub fn new() -> Self {
            Self {}
        }

        pub async fn save_snapshot(
            &self,
            _snapshot: &SourceSnapshot,
            _graph: &ArchitectureGraph,
        ) -> Result<(), crate::error::AppError> {
            Err(crate::error::AppError::Internal {
                message: "not implemented - Phase 7".into(),
            })
        }

        pub async fn load_snapshot(
            &self,
            _workspace_id: &WorkspaceId,
            _snapshot_id: &crate::domain::architecture::identifiers::SnapshotId,
        ) -> Result<crate::domain::ValidatedSnapshot, crate::error::AppError> {
            Err(crate::error::AppError::Internal {
                message: "not implemented - Phase 7".into(),
            })
        }

        pub async fn list_snapshots(
            &self,
            _workspace_id: &WorkspaceId,
        ) -> Result<Vec<SourceSnapshot>, crate::error::AppError> {
            Err(crate::error::AppError::Internal {
                message: "not implemented - Phase 7".into(),
            })
        }

        pub async fn delete_snapshot(
            &self,
            _snapshot_id: &crate::domain::architecture::identifiers::SnapshotId,
        ) -> Result<(), crate::error::AppError> {
            Err(crate::error::AppError::Internal {
                message: "not implemented - Phase 7".into(),
            })
        }
    }

    /// Cache database for incremental indexing.
    pub struct CacheDatabase {
        // Will be implemented in Phase 7
    }

    impl CacheDatabase {
        pub fn new() -> Self {
            Self {}
        }

        pub async fn get_file_hash(
            &self,
            _path: &Path,
        ) -> Result<Option<[u8; 32]>, crate::error::AppError> {
            Err(crate::error::AppError::Internal {
                message: "not implemented - Phase 7".into(),
            })
        }

        pub async fn set_file_hash(
            &self,
            _path: &Path,
            _hash: [u8; 32],
        ) -> Result<(), crate::error::AppError> {
            Err(crate::error::AppError::Internal {
                message: "not implemented - Phase 7".into(),
            })
        }
    }
}

/// Manifest adapter implementations.
pub mod manifest {
    use super::*;

    /// Cargo.toml manifest adapter.
    pub struct CargoManifestAdapter;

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
            let manifest_abs =
                PathBuf::from(&project.workspace_root_path).join(&project.manifest_path);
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

            let manifest_abs =
                PathBuf::from(&project.workspace_root_path).join(&project.manifest_path);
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

    /// Register all built-in manifest adapters.
    pub fn register_default_adapters(registry: &mut ManifestRegistry) {
        registry.register(Box::new(CargoManifestAdapter::new()));
        registry.register(Box::new(NpmManifestAdapter::new()));
        registry.register(Box::new(PnpmManifestAdapter::new()));
        registry.register(Box::new(TsConfigManifestAdapter::new()));
    }

    /// Typed `tsconfig.json` declarations Phase 1 records.
    fn tsconfig_inputs(manifest: &serde_json::Value) -> crate::domain::ManifestInputs {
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

        crate::domain::ManifestInputs {
            workspace_patterns: Vec::new(),
            extends,
            references,
            base_url,
            path_aliases,
        }
    }
}

/// File walker with classification, discovery diagnostics and Rayon integration.
pub mod walker {
    use super::*;
    use ::ignore::WalkBuilder;
    use rayon::prelude::*;

    /// Classified file entry ready for processing.
    #[derive(Debug, Clone)]
    pub struct ClassifiedFile {
        pub path: PathBuf,
        pub relative_path: String,
        pub classification: FileClassification,
        pub size: u64,
        /// Why this file cannot be analyzed, when its classification says so.
        pub reason: Option<String>,
    }

    impl ClassifiedFile {
        /// Whether this file may be read and hashed for analysis.
        pub fn is_admitted(&self) -> bool {
            !matches!(
                self.classification,
                FileClassification::Oversized
                    | FileClassification::Binary
                    | FileClassification::Unreadable
                    | FileClassification::Unsupported
            )
        }
    }

    /// Size, classification and, when it cannot be analyzed, the reason of one
    /// walked file.
    #[derive(Debug, Clone)]
    pub struct EntryProbe {
        pub size: u64,
        pub classification: FileClassification,
        pub reason: Option<String>,
    }

    /// A walker observation that is not a classified file.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum DiscoveryDiagnostic {
        /// Entry excluded by `.gitignore`, `.ignore`, `.archide.ignore` or a
        /// custom pattern.
        Excluded { path: String, is_dir: bool },
        /// Symlink encountered while following links is disabled.
        SymlinkNotFollowed { path: String },
        /// The walker could not read an entry.
        WalkError {
            path: Option<String>,
            message: String,
        },
    }

    impl DiscoveryDiagnostic {
        /// Deterministic ordering key: kind, then path, then detail.
        fn sort_key(&self) -> (u8, String, String) {
            match self {
                Self::Excluded { path, is_dir } => (0, path.clone(), format!("is_dir={}", is_dir)),
                Self::SymlinkNotFollowed { path } => (1, path.clone(), String::new()),
                Self::WalkError { path, message } => {
                    (2, path.clone().unwrap_or_default(), message.clone())
                }
            }
        }
    }

    /// Result of one discovery pass: the classified inventory plus everything the
    /// walker could not turn into a classified file.
    #[derive(Debug, Clone, Default)]
    pub struct DiscoveryResult {
        pub files: Vec<ClassifiedFile>,
        pub diagnostics: Vec<DiscoveryDiagnostic>,
    }

    /// Discover and classify files in a workspace.
    ///
    /// No entry is silently dropped: files are always classified (an entry whose
    /// metadata or content cannot be read is `Unreadable` with its reason), and
    /// exclusions, symlinks and walk errors are reported as diagnostics so the
    /// coordinator can turn them into warnings.
    pub fn discover_and_classify(
        root: &Path,
        config: &IndexingConfig,
        ignore: &mut ignore::WorkspaceIgnore,
    ) -> Result<DiscoveryResult, crate::error::AppError> {
        for pattern in &config.custom_ignore_patterns {
            ignore.add_custom_pattern(pattern.clone())?;
        }

        let mut builder = WalkBuilder::new(root);
        builder
            .follow_links(config.follow_symlinks)
            .hidden(false)
            .git_ignore(true)
            .git_global(false)
            .git_exclude(true);

        let walker = builder.build();
        let mut files = Vec::new();
        let mut diagnostics = Vec::new();

        for entry in walker {
            // A read error from the walker is reported and the walk continues, so
            // one unreadable path cannot hide the rest of the workspace.
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    diagnostics.push(DiscoveryDiagnostic::WalkError {
                        path: walk_error_path(&error).map(|path| {
                            path.strip_prefix(root)
                                .unwrap_or(&path)
                                .to_string_lossy()
                                .to_string()
                        }),
                        message: error.to_string(),
                    });
                    continue;
                }
            };

            let path = entry.path();
            let file_type = entry.file_type();
            let is_dir = file_type.is_some_and(|file_type| file_type.is_dir());
            let is_symlink = file_type.is_some_and(|file_type| file_type.is_symlink());

            let rel_path = path.strip_prefix(root).unwrap_or(path);
            let rel_str = rel_path.to_string_lossy().to_string();

            if ignore.is_ignored(rel_path, is_dir) {
                // The exclusion is reported once, at the excluded entry itself: an
                // ignored directory produces one diagnostic instead of one per
                // descendant, because its children are excluded through it.
                let parent = rel_path
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty());
                let parent_excluded = parent.is_some_and(|parent| ignore.is_ignored(parent, true));
                if !parent_excluded {
                    diagnostics.push(DiscoveryDiagnostic::Excluded {
                        path: rel_str,
                        is_dir,
                    });
                }
                continue;
            }

            if is_symlink {
                diagnostics.push(DiscoveryDiagnostic::SymlinkNotFollowed { path: rel_str });
                continue;
            }

            if !file_type.is_some_and(|file_type| file_type.is_file()) {
                continue;
            }

            let probe = probe_entry(path, rel_path, config.max_file_size as u64);
            files.push(ClassifiedFile {
                path: path.to_path_buf(),
                relative_path: rel_str,
                classification: probe.classification,
                size: probe.size,
                reason: probe.reason,
            });
        }

        // The underlying walk order depends on the filesystem; sorting by the
        // workspace-relative path keeps discovery deterministic.
        files.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
        diagnostics.sort_by_key(|diagnostic| diagnostic.sort_key());

        Ok(DiscoveryResult { files, diagnostics })
    }

    /// Path an `ignore` walk error refers to, when it names one.
    fn walk_error_path(error: &::ignore::Error) -> Option<PathBuf> {
        match error {
            ::ignore::Error::WithPath { path, .. } => Some(path.clone()),
            ::ignore::Error::Loop { child, .. } => Some(child.clone()),
            _ => None,
        }
    }

    /// Probe one walked file: size, classification and, when it cannot be
    /// analyzed, the reason.
    ///
    /// An entry whose metadata cannot be read is classified `Unreadable` rather
    /// than returned as an error, so it stays in the inventory and never reaches
    /// the hashing stage that would present it as verified content.
    pub fn probe_entry(abs_path: &Path, rel_path: &Path, max_file_size: u64) -> EntryProbe {
        let size = match std::fs::metadata(abs_path) {
            Ok(metadata) => metadata.len(),
            Err(error) => {
                return EntryProbe {
                    size: 0,
                    classification: FileClassification::Unreadable,
                    reason: Some(format!("metadata unavailable: {}", error)),
                };
            }
        };

        if size > max_file_size {
            return EntryProbe {
                size,
                classification: FileClassification::Oversized,
                reason: Some(format!(
                    "file size {} exceeds the limit of {} bytes",
                    size, max_file_size
                )),
            };
        }

        let (classification, reason) = classify_file(rel_path, abs_path);
        EntryProbe {
            size,
            classification,
            reason,
        }
    }

    /// Classify a file based on path, name, and content.
    ///
    /// Returns the classification together with the reason when the content could
    /// not be probed.
    fn classify_file(rel_path: &Path, abs_path: &Path) -> (FileClassification, Option<String>) {
        let file_name = rel_path.file_name().and_then(|n| n.to_str()).unwrap_or("");

        if file_name == "Cargo.toml"
            || file_name == "package.json"
            || file_name == "pnpm-workspace.yaml"
            || file_name == "tsconfig.json"
            || file_name == "Cargo.lock"
            || file_name == "pnpm-lock.yaml"
            || file_name == "yarn.lock"
            || file_name == "package-lock.json"
        {
            return (FileClassification::Manifest, None);
        }

        if file_name == ".gitignore" || file_name == ".ignore" || file_name == ".archide.ignore" {
            return (FileClassification::IgnoreConfiguration, None);
        }

        if file_name.ends_with(".toml")
            || file_name.ends_with(".json")
            || file_name.ends_with(".yaml")
            || file_name.ends_with(".yml")
            || file_name == "Cargo.lock"
        {
            return (FileClassification::ProjectConfiguration, None);
        }

        let source_extensions = [
            "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go", "java", "kt", "scala", "cpp",
            "cc", "cxx", "c", "h", "hpp", "cs", "fs", "vb", "rb", "php", "swift", "zig",
        ];

        if let Some(ext) = rel_path.extension().and_then(|e| e.to_str())
            && source_extensions.contains(&ext)
        {
            return (FileClassification::SourceCode, None);
        }

        match std::fs::read(abs_path) {
            Ok(content) if std::str::from_utf8(&content).is_err() => (
                FileClassification::Binary,
                Some("content is not valid UTF-8".to_string()),
            ),
            Ok(_) => (FileClassification::OtherText, None),
            Err(error) => (
                FileClassification::Unreadable,
                Some(format!("content could not be read: {}", error)),
            ),
        }
    }

    /// Read and hash files in parallel using Rayon.
    ///
    /// Non-admitted files are never read: they return an error instead of a hash,
    /// so no consumer can mistake their zero hash for verified content.
    pub fn read_and_hash_parallel(
        files: Vec<ClassifiedFile>,
        max_size: usize,
    ) -> Vec<(ClassifiedFile, Result<[u8; 32], crate::error::AppError>)> {
        files
            .into_par_iter()
            .map(|file| {
                let hash = if !file.is_admitted() {
                    Err(crate::error::AppError::Internal {
                        message: "file not hashed".into(),
                    })
                } else {
                    filesystem::read_file_bounded(&file.path, max_size)
                        .map(|content| hashing::hash_content(&content))
                };
                (file, hash)
            })
            .collect()
    }
}

/// Indexing coordinator with shared Rayon pool and session management.
pub mod indexing_coordinator {
    use crate::domain::{
        AnalysisWarning, CancellationToken, IndexingConfig, IndexingProgress, IndexingSession,
        IndexingStatus, ManifestRegistry, SessionId, Severity, SourceSnapshot, WarningCode,
        WorkspaceId, workspace::FileClassification,
    };
    use crate::error::AppError;
    use crate::infrastructure::filesystem;
    use crate::infrastructure::hashing;
    use crate::infrastructure::ignore::WorkspaceIgnore;
    use crate::infrastructure::walker::{self, ClassifiedFile, DiscoveryDiagnostic};
    use rayon::ThreadPoolBuilder;
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::{Arc, LazyLock, RwLock};
    use std::time::SystemTime;

    /// Global Rayon thread pool shared across all indexing sessions.
    static GLOBAL_THREAD_POOL: LazyLock<rayon::ThreadPool> = LazyLock::new(|| {
        ThreadPoolBuilder::new()
            .num_threads(available_parallelism())
            .build()
            .expect("Failed to create global thread pool")
    });

    /// Worker count for the shared pool, taken from the standard library.
    fn available_parallelism() -> usize {
        std::thread::available_parallelism()
            .map(|parallelism| parallelism.get())
            .unwrap_or(1)
    }

    /// Build one file-scoped warning with a deterministic identity.
    fn file_warning(
        workspace_id: &WorkspaceId,
        code: WarningCode,
        severity: Severity,
        file_path: &str,
        subject: &str,
        message: String,
    ) -> AnalysisWarning {
        AnalysisWarning::new(
            code,
            severity,
            workspace_id.clone(),
            subject.to_string(),
            message,
        )
        .with_file_path(file_path.to_string())
    }

    /// Warnings for the files discovery classified as not analyzable.
    pub(crate) fn classification_warnings(
        workspace_id: &WorkspaceId,
        files: &[ClassifiedFile],
    ) -> Vec<AnalysisWarning> {
        files
            .iter()
            .filter_map(|file| {
                let (code, subject) = match file.classification {
                    FileClassification::Oversized => {
                        (WarningCode::FileTooLarge, "File exceeds the size limit")
                    }
                    FileClassification::Binary => {
                        (WarningCode::BinaryFileSkipped, "Binary file excluded")
                    }
                    FileClassification::Unreadable => {
                        (WarningCode::FileUnreadable, "File could not be read")
                    }
                    _ => return None,
                };
                let message = file.reason.clone().unwrap_or_else(|| subject.to_string());
                Some(file_warning(
                    workspace_id,
                    code,
                    Severity::Warning,
                    &file.relative_path,
                    subject,
                    message,
                ))
            })
            .collect()
    }

    /// Warnings for the entries the walker could not turn into classified files.
    ///
    /// Exclusions and unfollowed symlinks are expected policy outcomes, so they
    /// are `Info`; a walk error means part of the workspace could not be inspected
    /// and is reported as an `Error`.
    pub(crate) fn diagnostic_warnings(
        workspace_id: &WorkspaceId,
        diagnostics: &[DiscoveryDiagnostic],
    ) -> Vec<AnalysisWarning> {
        diagnostics
            .iter()
            .map(|diagnostic| match diagnostic {
                DiscoveryDiagnostic::Excluded { path, is_dir } => file_warning(
                    workspace_id,
                    WarningCode::ExcludedByIgnoreRule,
                    Severity::Info,
                    path,
                    if *is_dir {
                        "Directory excluded by ignore rule"
                    } else {
                        "File excluded by ignore rule"
                    },
                    "the path matches a declared ignore rule and was not analyzed".to_string(),
                ),
                DiscoveryDiagnostic::SymlinkNotFollowed { path } => file_warning(
                    workspace_id,
                    WarningCode::SymlinkNotFollowed,
                    Severity::Info,
                    path,
                    "Symlink not followed",
                    "symlink following is disabled by configuration".to_string(),
                ),
                DiscoveryDiagnostic::WalkError { path, message } => {
                    let warning = AnalysisWarning::new(
                        WarningCode::InternalError,
                        Severity::Error,
                        workspace_id.clone(),
                        "Directory walk error".to_string(),
                        message.clone(),
                    );
                    match path {
                        Some(path) => warning.with_file_path(path.clone()),
                        None => warning,
                    }
                }
            })
            .collect()
    }

    /// Build the snapshot entry for one classified file and its hash attempt.
    ///
    /// A file that was admitted but could not be read is recorded as `Unreadable`
    /// with `admitted: false` and its reason, so a failed read is never stored as
    /// a zero hash presented as verified content.
    pub(crate) fn snapshot_entry(
        file: &ClassifiedFile,
        hash_result: &Result<[u8; 32], AppError>,
    ) -> crate::domain::architecture::snapshot::SnapshotFileEntry {
        let admitted = file.is_admitted() && hash_result.is_ok();
        let (classification, content_hash, reason) = match hash_result {
            Ok(hash) if admitted => (file.classification, *hash, file.reason.clone()),
            Ok(_) => (file.classification, [0u8; 32], file.reason.clone()),
            Err(error) if file.is_admitted() => (
                FileClassification::Unreadable,
                [0u8; 32],
                Some(error.to_string()),
            ),
            Err(_) => (file.classification, [0u8; 32], file.reason.clone()),
        };
        let modified = filesystem::file_metadata(&file.path)
            .ok()
            .and_then(|metadata| metadata.modified().ok())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let skip_reason =
            reason.or_else(|| (!admitted).then(|| format!("not analyzed: {:?}", classification)));

        crate::domain::architecture::snapshot::SnapshotFileEntry {
            path: file.relative_path.clone(),
            content_hash,
            size: file.size,
            modified,
            language: None,
            parsed: admitted,
            classification,
            admitted,
            skip_reason,
        }
    }

    /// Indexing coordinator managing sessions and shared resources.
    pub struct IndexingCoordinator {
        /// Active sessions
        sessions: Arc<RwLock<HashMap<SessionId, IndexingSession>>>,
        /// Per-session cooperative cancellation tokens
        tokens: Arc<RwLock<HashMap<SessionId, CancellationToken>>>,
        /// Shared Rayon thread pool
        thread_pool: &'static rayon::ThreadPool,
        /// Manifest registry shared with workspace discovery
        #[allow(
            dead_code,
            reason = "held so discovery and indexing share one registry instance"
        )]
        manifest_registry: Arc<ManifestRegistry>,
    }

    impl IndexingCoordinator {
        /// Build a coordinator with the default manifest adapters registered.
        pub fn new() -> Self {
            let mut registry = ManifestRegistry::new();
            super::manifest::register_default_adapters(&mut registry);
            Self::with_registry(Arc::new(registry))
        }

        /// Build a coordinator over an existing registry so the application can
        /// share exactly one registry instance between discovery and indexing.
        pub fn with_registry(manifest_registry: Arc<ManifestRegistry>) -> Self {
            Self {
                sessions: Arc::new(RwLock::new(HashMap::new())),
                tokens: Arc::new(RwLock::new(HashMap::new())),
                thread_pool: &GLOBAL_THREAD_POOL,
                manifest_registry,
            }
        }

        /// Start a new indexing session for a workspace.
        ///
        /// Only one non-terminal session may exist per workspace, so two runs can
        /// never publish conflicting snapshots.
        pub fn start_session(
            &self,
            workspace_id: WorkspaceId,
            config: IndexingConfig,
        ) -> Result<SessionId, AppError> {
            let mut sessions = self.sessions.write().unwrap();

            if sessions
                .values()
                .any(|session| session.workspace_id == workspace_id && !session.is_terminal())
            {
                return Err(AppError::Internal {
                    message: format!(
                        "indexing session already active for workspace: {}",
                        workspace_id.0
                    ),
                });
            }

            let session = IndexingSession::new(workspace_id, config);
            let session_id = session.id.clone();

            sessions.insert(session_id.clone(), session);
            self.tokens
                .write()
                .unwrap()
                .insert(session_id.clone(), CancellationToken::new());
            Ok(session_id)
        }

        /// Get a session by ID.
        pub fn get_session(&self, session_id: &SessionId) -> Option<IndexingSession> {
            self.sessions.read().unwrap().get(session_id).cloned()
        }

        /// Cancel a session: flips its cancellation token so running work stops
        /// and marks the session cancelled unless it already reached a terminal
        /// state.
        pub fn cancel_session(&self, session_id: &SessionId) -> Result<(), AppError> {
            let mut sessions = self.sessions.write().unwrap();
            let Some(session) = sessions.get_mut(session_id) else {
                return Err(AppError::Internal {
                    message: "session not found".into(),
                });
            };

            if let Some(token) = self.tokens.read().unwrap().get(session_id) {
                token.cancel();
            }
            if !session.is_terminal() {
                session.cancel();
            }

            Ok(())
        }

        /// Remove a session and its cancellation token.
        #[allow(
            dead_code,
            reason = "session teardown keeps the token map in sync with the session map"
        )]
        pub fn remove_session(&self, session_id: &SessionId) -> bool {
            let removed = self.sessions.write().unwrap().remove(session_id).is_some();
            self.tokens.write().unwrap().remove(session_id);
            removed
        }

        /// List all sessions.
        pub fn list_sessions(&self) -> Vec<IndexingSession> {
            self.sessions.read().unwrap().values().cloned().collect()
        }

        /// Get active (non-terminal) sessions.
        #[allow(
            dead_code,
            reason = "session lifecycle API used by the Tauri session layer and tests"
        )]
        pub fn list_active_sessions(&self) -> Vec<IndexingSession> {
            self.sessions
                .read()
                .unwrap()
                .values()
                .filter(|s| !s.is_terminal())
                .cloned()
                .collect()
        }

        /// Retry a cancelled/failed session (creates new session).
        pub fn retry_session(&self, session_id: &SessionId) -> Result<SessionId, AppError> {
            let sessions = self.sessions.read().unwrap();
            let old_session = sessions.get(session_id).ok_or_else(|| AppError::Internal {
                message: "session not found".into(),
            })?;

            let workspace_id = old_session.workspace_id.clone();
            let config = old_session.config.clone();
            drop(sessions);

            self.start_session(workspace_id, config)
        }

        /// Run the indexing process for a session.
        /// This executes the full indexing pipeline in the background.
        pub fn run_indexing(&self, session_id: &SessionId) -> Result<(), AppError> {
            let session = {
                let sessions = self.sessions.read().unwrap();
                sessions.get(session_id).cloned()
            };

            let Some(mut session) = session else {
                return Err(AppError::Internal {
                    message: "session not found".into(),
                });
            };

            let workspace_root = Path::new(&session.workspace_id.0).to_path_buf();
            let config = session.config.clone();
            let cancellation_token = self
                .tokens
                .read()
                .unwrap()
                .get(session_id)
                .cloned()
                .ok_or_else(|| AppError::Internal {
                    message: format!("cancellation token missing for session: {}", session_id.0),
                })?;

            // Update status to discovering
            self.update_session_status(
                session_id,
                IndexingStatus::Discovering,
                Some("Discovering workspace structure".into()),
            )?;

            // Step 1: Create workspace ignore matcher
            let mut ignore = WorkspaceIgnore::new(&workspace_root)?;

            // Step 2: Discover and classify files
            self.update_session_status(
                session_id,
                IndexingStatus::Discovering,
                Some("Discovering and classifying files".into()),
            )?;
            let classified_files =
                walker::discover_and_classify(&workspace_root, &config, &mut ignore)?;

            session.progress.total_files = classified_files.files.len();

            // Classifications and walker diagnostics become structured warnings, so
            // nothing the pipeline skips is invisible: oversized, binary, unreadable,
            // ignored, symlinked and unreadable-by-the-walker entries all report why.
            let mut warnings =
                classification_warnings(&session.workspace_id, &classified_files.files);
            warnings.extend(diagnostic_warnings(
                &session.workspace_id,
                &classified_files.diagnostics,
            ));
            for warning in warnings {
                session.add_warning(warning);
            }
            session.progress.error_count = session.warnings.by_severity(Severity::Error).len();
            // Store the session now so a cancelled or failed run still carries the
            // diagnostics collected before it stopped.
            self.update_session(session_id, session.clone())?;
            self.update_session_progress(session_id, session.progress.clone())?;

            // Step 3: Read and hash files in parallel
            self.update_session_status(
                session_id,
                IndexingStatus::Hashing,
                Some("Reading and hashing files".into()),
            )?;

            // Process in batches to maintain progress updates
            let batch_size = 100;
            let mut processed = 0;
            let mut file_entries = std::collections::BTreeMap::new();

            for chunk in classified_files.files.chunks(batch_size) {
                if cancellation_token.is_cancelled() {
                    self.cancel_session(session_id)?;
                    return Ok(());
                }

                let results = self.thread_pool.install(|| {
                    walker::read_and_hash_parallel(chunk.to_vec(), config.max_file_size)
                });

                for (file, hash_result) in results {
                    processed += 1;
                    session.progress.processed_files = processed;
                    session.progress.current_file = Some(file.relative_path.clone());

                    // An admitted file that could not be read is a warning at the
                    // point it fails; files the walker already excluded were
                    // reported during discovery and are not reported twice.
                    if file.is_admitted() && hash_result.is_err() {
                        let warning = file_warning(
                            &session.workspace_id,
                            WarningCode::FileUnreadable,
                            Severity::Warning,
                            &file.relative_path,
                            "File could not be read",
                            hash_result
                                .as_ref()
                                .err()
                                .map(|error| error.to_string())
                                .unwrap_or_default(),
                        );
                        session.add_warning(warning);
                        session.progress.error_count =
                            session.warnings.by_severity(Severity::Error).len();
                        self.update_session(session_id, session.clone())?;
                    }

                    file_entries.insert(
                        file.relative_path.clone(),
                        snapshot_entry(&file, &hash_result),
                    );

                    self.update_session_progress(session_id, session.progress.clone())?;
                }
            }

            // Step 4: Build snapshot
            self.update_session_status(
                session_id,
                IndexingStatus::Verifying,
                Some("Building source snapshot".into()),
            )?;

            let config_hash = crate::infrastructure::config::GlobalConfig::default().hash();
            let adapter_versions = vec![
                ("cargo".to_string(), "0.1.0".to_string()),
                ("npm".to_string(), "0.1.0".to_string()),
                ("pnpm".to_string(), "0.1.0".to_string()),
                ("typescript".to_string(), "0.1.0".to_string()),
            ];

            let snapshot = SourceSnapshot::new(
                session.workspace_id.clone(),
                env!("CARGO_PKG_VERSION").to_string(),
                config_hash,
                adapter_versions,
                file_entries,
            );

            // Step 5: Verify snapshot consistency
            self.update_session_status(
                session_id,
                IndexingStatus::Verifying,
                Some("Verifying snapshot consistency".into()),
            )?;

            // Re-discover and verify. The second pass builds its entries exactly
            // like the first one, so a file that cannot be read is compared as an
            // unadmitted entry instead of aborting the run.
            let current_classified =
                walker::discover_and_classify(&workspace_root, &config, &mut ignore)?;
            let mut current_entries = std::collections::BTreeMap::new();

            for file in &current_classified.files {
                let hash = if file.is_admitted() {
                    hashing::hash_file(&file.path, config.max_file_size)
                } else {
                    Err(AppError::Internal {
                        message: "file not hashed".into(),
                    })
                };
                current_entries.insert(file.relative_path.clone(), snapshot_entry(file, &hash));
            }

            let verification = snapshot.verify(&current_entries);
            if !verification.is_consistent {
                // Snapshot changed during indexing - fail
                session
                    .fail("Snapshot verification failed: workspace changed during indexing".into());
                self.update_session(session_id, session)?;
                return Err(AppError::Internal {
                    message: "Snapshot verification failed".into(),
                });
            }

            // Step 6: Complete the session atomically. Observers must never see a
            // completed session without its snapshot id, and cancelled work must
            // never publish a snapshot.
            if cancellation_token.is_cancelled() {
                self.cancel_session(session_id)?;
                return Ok(());
            }

            session.progress.message = Some("Indexing completed".into());
            session.complete(snapshot.id);
            self.update_session(session_id, session)?;

            Ok(())
        }

        /// Update session status and message.
        ///
        /// A terminal status is never overwritten, so cancelling a running session
        /// cannot be undone by a late progress update.
        pub(crate) fn update_session_status(
            &self,
            session_id: &SessionId,
            status: IndexingStatus,
            message: Option<String>,
        ) -> Result<(), AppError> {
            let mut sessions = self.sessions.write().unwrap();
            if let Some(session) = sessions.get_mut(session_id) {
                if session.progress.status.is_terminal() {
                    return Ok(());
                }
                session.progress.status = status;
                session.progress.message = message;
            }
            Ok(())
        }

        /// Update session progress, preserving a terminal status.
        fn update_session_progress(
            &self,
            session_id: &SessionId,
            progress: IndexingProgress,
        ) -> Result<(), AppError> {
            let mut sessions = self.sessions.write().unwrap();
            if let Some(session) = sessions.get_mut(session_id) {
                if session.progress.status.is_terminal() {
                    return Ok(());
                }
                session.progress = progress;
            }
            Ok(())
        }

        /// Update entire session, preserving a terminal status.
        fn update_session(
            &self,
            session_id: &SessionId,
            session: IndexingSession,
        ) -> Result<(), AppError> {
            let mut sessions = self.sessions.write().unwrap();
            if sessions
                .get(session_id)
                .is_some_and(|current| current.is_terminal())
            {
                return Ok(());
            }
            sessions.insert(session_id.clone(), session);
            Ok(())
        }

        /// Get the global thread pool (for external use if needed).
        #[allow(
            dead_code,
            reason = "shared-pool identity is inspected by tests and diagnostics"
        )]
        pub fn thread_pool(&self) -> &rayon::ThreadPool {
            self.thread_pool
        }

        /// Get manifest registry.
        #[allow(
            dead_code,
            reason = "registry is inspected by tests until project discovery consumes it"
        )]
        pub fn manifest_registry(&self) -> &ManifestRegistry {
            &self.manifest_registry
        }
    }

    /// Session manager for Tauri integration.
    #[allow(
        dead_code,
        reason = "Tauri channel integration used by the IPC layer and inspected by tests"
    )]
    pub struct SessionManager {
        coordinator: Arc<IndexingCoordinator>,
        /// Channels for progress updates (Tauri channels)
        channels: Arc<RwLock<HashMap<SessionId, tauri::ipc::Channel<IndexingProgress>>>>,
    }

    #[allow(
        dead_code,
        reason = "Tauri channel integration used by the IPC layer and inspected by tests"
    )]
    impl SessionManager {
        pub fn new() -> Self {
            Self {
                coordinator: Arc::new(IndexingCoordinator::new()),
                channels: Arc::new(RwLock::new(HashMap::new())),
            }
        }

        pub fn start_indexing(
            &self,
            workspace_id: WorkspaceId,
            config: IndexingConfig,
            channel: tauri::ipc::Channel<IndexingProgress>,
        ) -> Result<SessionId, AppError> {
            let session_id = self.coordinator.start_session(workspace_id, config)?;

            // Store channel for progress updates
            self.channels
                .write()
                .unwrap()
                .insert(session_id.clone(), channel);

            // Spawn indexing work in background
            let coordinator = self.coordinator.clone();
            let session_id_clone = session_id.clone();
            let channels = self.channels.clone();

            std::thread::spawn(move || {
                let _ = coordinator.run_indexing(&session_id_clone);

                // Send final progress update
                if let Some(session) = coordinator.get_session(&session_id_clone) {
                    let channels_guard = channels.read().unwrap();
                    if let Some(channel) = channels_guard.get(&session_id_clone) {
                        let _ = channel.send(session.progress);
                    }
                }
            });

            Ok(session_id)
        }

        pub fn cancel_indexing(&self, session_id: &SessionId) -> Result<(), AppError> {
            self.coordinator.cancel_session(session_id)
        }

        pub fn get_session(&self, session_id: &SessionId) -> Option<IndexingSession> {
            self.coordinator.get_session(session_id)
        }

        pub fn list_sessions(&self) -> Vec<IndexingSession> {
            self.coordinator.list_sessions()
        }

        /// Get reference to the coordinator (for testing).
        pub fn coordinator(&self) -> &Arc<IndexingCoordinator> {
            &self.coordinator
        }
    }
}

/// Workspace discovery: root validation, project discovery and multi-workspace
/// management.
pub mod workspace_discovery {
    use super::*;
    use crate::domain::{
        ManifestRegistry, Project, ProjectId, ProjectKind, Workspace, WorkspaceId,
    };
    use crate::error::AppError;
    use crate::infrastructure::config::{GlobalConfig, ProjectConfig};

    /// Source file extensions recognized by Phase 1 discovery.
    const SOURCE_EXTENSIONS: &[&str] = &[
        "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go", "java", "kt", "scala", "cpp",
        "cc", "cxx", "c", "h", "hpp", "cs", "fs", "vb", "rb", "php", "swift", "zig",
    ];

    /// Workspace discovery service.
    #[allow(
        dead_code,
        reason = "workspace discovery is consumed by application services and tests"
    )]
    pub struct WorkspaceDiscoveryService {
        global_config: GlobalConfig,
    }

    #[allow(
        dead_code,
        reason = "workspace discovery is consumed by application services and tests"
    )]
    impl WorkspaceDiscoveryService {
        pub fn new(global_config: GlobalConfig) -> Self {
            Self { global_config }
        }

        /// Validate a root path and open it as a workspace.
        pub fn open_workspace(&self, root_path: PathBuf) -> Result<Workspace, AppError> {
            if !root_path.exists() {
                return Err(AppError::Internal {
                    message: format!("Workspace path does not exist: {}", root_path.display()),
                });
            }

            if !root_path.is_dir() {
                return Err(AppError::Internal {
                    message: format!("Workspace path is not a directory: {}", root_path.display()),
                });
            }

            let canonical = root_path
                .canonicalize()
                .map_err(|error| AppError::Internal {
                    message: format!("Failed to canonicalize path: {}", error),
                })?;

            let workspace = Workspace::new(canonical.clone());

            // Project-specific configuration is loaded here; a later phase merges
            // its ignore rules into the workspace configuration.
            let _project_config = ProjectConfig::load(&canonical).unwrap_or_default();

            Ok(workspace)
        }

        /// Discover the projects declared by manifests in a workspace.
        pub fn discover_projects(
            &self,
            workspace: &Workspace,
            manifest_registry: &ManifestRegistry,
        ) -> Result<Vec<Project>, AppError> {
            let mut projects = Vec::new();
            let mut seen_manifests = std::collections::HashSet::new();

            for manifest_path in self.find_manifest_files(&workspace.root_path)? {
                let canonical_manifest = manifest_path
                    .canonicalize()
                    .unwrap_or_else(|_| manifest_path.clone());
                if !seen_manifests.insert(canonical_manifest.clone()) {
                    continue;
                }

                let Some(adapter) = manifest_registry.find_for_file(&canonical_manifest) else {
                    continue;
                };

                let rel_path = canonical_manifest
                    .strip_prefix(&workspace.root_path)
                    .unwrap_or(&canonical_manifest)
                    .to_string_lossy()
                    .to_string();

                for mut project in
                    adapter.detect_projects(&canonical_manifest, &workspace.root_path)
                {
                    project.workspace_id = workspace.id.clone();
                    project.id = ProjectId::from_manifest_path(&workspace.id, &rel_path);
                    project.workspace_root_path = workspace.root_path.to_string_lossy().to_string();

                    let packages = adapter.extract_packages(&project);
                    project.packages = packages;

                    projects.push(project);
                }
            }

            // A workspace with source files but no recognized manifest still gets
            // an inferred project so the UI can open it.
            if projects.is_empty() && self.has_source_files(&workspace.root_path)? {
                projects.push(self.create_inferred_project(workspace)?);
            }

            Ok(projects)
        }

        /// Find every known manifest file in a workspace.
        fn find_manifest_files(&self, root: &Path) -> Result<Vec<PathBuf>, AppError> {
            let mut manifests = Vec::new();
            let walker = ::ignore::WalkBuilder::new(root)
                .hidden(false)
                .git_ignore(false)
                .git_global(false)
                .git_exclude(false)
                .build();

            for entry in walker.flatten() {
                let path = entry.path();
                if !entry
                    .file_type()
                    .is_some_and(|file_type| file_type.is_file())
                {
                    continue;
                }

                let file_name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("");
                if matches!(
                    file_name,
                    "Cargo.toml" | "package.json" | "pnpm-workspace.yaml" | "tsconfig.json"
                ) {
                    manifests.push(path.to_path_buf());
                }
            }

            manifests.sort();
            Ok(manifests)
        }

        /// Check if a workspace contains any source file.
        fn has_source_files(&self, root: &Path) -> Result<bool, AppError> {
            let walker = ::ignore::WalkBuilder::new(root)
                .hidden(false)
                .git_ignore(true)
                .git_global(false)
                .git_exclude(true)
                .build();

            for entry in walker.flatten() {
                let path = entry.path();
                if !entry
                    .file_type()
                    .is_some_and(|file_type| file_type.is_file())
                {
                    continue;
                }

                let Some(extension) = path.extension().and_then(|extension| extension.to_str())
                else {
                    continue;
                };
                if SOURCE_EXTENSIONS.contains(&extension) {
                    return Ok(true);
                }
            }

            Ok(false)
        }

        /// Create the inferred project for a workspace without manifests.
        fn create_inferred_project(&self, workspace: &Workspace) -> Result<Project, AppError> {
            let root_name = workspace
                .root_path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("inferred-project");

            let mut project = Project::new(
                workspace.id.clone(),
                ProjectKind::Inferred,
                format!("{} (inferred)", root_name),
                "inferred".to_string(),
                ".".to_string(),
                workspace.root_path.to_string_lossy().to_string(),
                true,
            );
            project.id = ProjectId::from_manifest_path(&workspace.id, "inferred");

            Ok(project)
        }

        /// Validate that a workspace can be opened.
        pub fn validate_workspace(&self, path: &Path) -> Result<(), AppError> {
            if !path.exists() {
                return Err(AppError::Internal {
                    message: "Path does not exist".into(),
                });
            }
            if !path.is_dir() {
                return Err(AppError::Internal {
                    message: "Path is not a directory".into(),
                });
            }

            path.canonicalize().map_err(|error| AppError::Internal {
                message: format!("Failed to canonicalize path: {}", error),
            })?;

            Ok(())
        }
    }

    /// Workspace state for multi-workspace management.
    #[allow(
        dead_code,
        reason = "multi-workspace manager is consumed by application services and tests"
    )]
    #[derive(Debug, Default)]
    pub struct WorkspaceManager {
        workspaces: BTreeMap<WorkspaceId, Workspace>,
        active_workspace: Option<WorkspaceId>,
    }

    #[allow(
        dead_code,
        reason = "multi-workspace manager is consumed by application services and tests"
    )]
    impl WorkspaceManager {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn open_workspace(&mut self, root_path: PathBuf) -> Result<Workspace, AppError> {
            let service = WorkspaceDiscoveryService::new(
                crate::infrastructure::config::GlobalConfig::default(),
            );
            let workspace = service.open_workspace(root_path)?;
            let workspace_id = workspace.id.clone();

            self.workspaces
                .insert(workspace_id.clone(), workspace.clone());
            self.active_workspace = Some(workspace_id);

            Ok(workspace)
        }

        pub fn close_workspace(&mut self, workspace_id: &WorkspaceId) -> bool {
            let removed = self.workspaces.remove(workspace_id).is_some();
            if self.active_workspace.as_ref() == Some(workspace_id) {
                self.active_workspace = self.workspaces.keys().next().cloned();
            }
            removed
        }

        pub fn get_workspace(&self, workspace_id: &WorkspaceId) -> Option<&Workspace> {
            self.workspaces.get(workspace_id)
        }

        pub fn list_workspaces(&self) -> Vec<&Workspace> {
            self.workspaces.values().collect()
        }

        pub fn get_active_workspace(&self) -> Option<&Workspace> {
            self.active_workspace
                .as_ref()
                .and_then(|id| self.workspaces.get(id))
        }

        pub fn set_active_workspace(&mut self, workspace_id: WorkspaceId) -> bool {
            if self.workspaces.contains_key(&workspace_id) {
                self.active_workspace = Some(workspace_id);
                true
            } else {
                false
            }
        }
    }
}

#[cfg(test)]
mod indexing_coordinator_tests;
#[cfg(test)]
mod manifest_adapters_tests;
#[cfg(test)]
mod walker_tests;
#[cfg(test)]
mod workspace_discovery_tests;
