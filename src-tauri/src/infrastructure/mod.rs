//! Infrastructure layer - concrete implementations of domain interfaces.
//!
//! This layer contains implementations that depend on external systems:
//! filesystem, Tree-sitter, SQLite, etc.

pub mod filesystem;
pub mod ignore;
pub mod hashing;
pub mod config;
pub mod persistence;

use crate::domain::{
    WorkspaceId, ProjectId, PackageId, SourceSnapshot, SnapshotFileEntry,
    SnapshotVerification, SnapshotIssue, ArchitectureGraph, GraphProjection,
    AnalysisWarning, WarningCode, Severity, WarningCollection,
    IndexingConfig, IndexingProgress, IndexingStatus,
    Project, Package, PackageDependency, DependencyKind,
    ManifestAdapter, ManifestRegistry,
    Workspace, ProjectRef, IgnoreConfig,
};
use std::path::{Path, PathBuf};
use std::collections::BTreeMap;
use std::time::SystemTime;

/// Filesystem operations for workspace discovery.
pub mod filesystem {
    use super::*;

    /// Discover all files in a workspace respecting ignore rules.
    pub fn discover_files(
        root: &Path,
        config: &IndexingConfig,
    ) -> Result<Vec<PathBuf>, crate::error::AppError> {
        use ignore::WalkBuilder;
        
        let mut builder = WalkBuilder::new(root);
        builder
            .follow_links(config.follow_symlinks)
            .max_file_size(Some(config.max_file_size as u64))
            .hidden(false)
            .git_ignore(true)
            .git_global(true)
            .git_exclude(true);

        // Add custom ignore patterns
        for pattern in &config.custom_ignore_patterns {
            builder.add_ignore(pattern);
        }

        let walker = builder.build();
        let mut files = Vec::new();

        for entry in walker {
            match entry {
                Ok(e) => {
                    if e.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
                        files.push(e.into_path());
                    }
                }
                Err(e) => {
                    // Log error but continue
                    eprintln!("Walk error: {}", e);
                }
            }
        }

        Ok(files)
    }

    /// Read file content with size limit.
    pub fn read_file_bounded(path: &Path, max_size: usize) -> Result<Vec<u8>, crate::error::AppError> {
        let metadata = std::fs::metadata(path)?;
        if metadata.len() > max_size as u64 {
            return Err(crate::error::AppError::Internal {
                message: format!("file too large: {} > {}", metadata.len(), max_size),
            });
        }
        Ok(std::fs::read(path)?)
    }

    /// Check if path is a symlink.
    pub fn is_symlink(path: &Path) -> bool {
        std::fs::read_link(path).is_ok()
    }

    /// Get file metadata.
    pub fn file_metadata(path: &Path) -> Result<std::fs::Metadata, crate::error::AppError> {
        Ok(std::fs::metadata(path)?)
    }
}

/// Ignore rule handling (.gitignore, .ignore, .archide.ignore).
pub mod ignore {
    use super::*;
    use ignore::gitignore::Gitignore;
    use std::sync::Arc;

    /// Combined ignore matcher for a workspace.
    pub struct WorkspaceIgnore {
        gitignore: Option<Arc<Gitignore>>,
        ignore: Option<Arc<Gitignore>>,
        archide_ignore: Option<Arc<Gitignore>>,
        custom: Vec<String>,
    }

    impl WorkspaceIgnore {
        pub fn new(root: &Path) -> Result<Self, crate::error::AppError> {
            let gitignore = Self::load_gitignore(root);
            let ignore = Self::load_ignore(root);
            let archide_ignore = Self::load_or_create_archide_ignore(root)?;
            Ok(Self {
                gitignore,
                ignore,
                archide_ignore,
                custom: Vec::new(),
            })
        }

        fn load_gitignore(root: &Path) -> Option<Arc<Gitignore>> {
            let path = root.join(".gitignore");
            if path.exists() {
                Gitignore::new(path).ok().map(Arc::new)
            } else {
                None
            }
        }

        fn load_ignore(root: &Path) -> Option<Arc<Gitignore>> {
            let path = root.join(".ignore");
            if path.exists() {
                Gitignore::new(path).ok().map(Arc::new)
            } else {
                None
            }
        }

        fn load_or_create_archide_ignore(root: &Path) -> Result<Option<Arc<Gitignore>>, crate::error::AppError> {
            let path = root.join(".archide.ignore");
            if path.exists() {
                Ok(Gitignore::new(path).ok().map(Arc::new))
            } else {
                // Create default .archide.ignore
                let default = crate::domain::DEFAULT_ARCHIDE_IGNORE;
                std::fs::write(&path, default)?;
                Ok(Gitignore::new(path).ok().map(Arc::new))
            }
        }

        /// Check if a path should be ignored.
        pub fn is_ignored(&self, path: &Path, is_dir: bool) -> bool {
            if let Some(ref gi) = self.gitignore {
                if gi.matched(path, is_dir).is_ignore() {
                    return true;
                }
            }
            if let Some(ref ig) = self.ignore {
                if ig.matched(path, is_dir).is_ignore() {
                    return true;
                }
            }
            if let Some(ref ai) = self.archide_ignore {
                if ai.matched(path, is_dir).is_ignore() {
                    return true;
                }
            }
            // Custom patterns (simplified)
            for pattern in &self.custom {
                if path.to_string_lossy().contains(pattern) {
                    return true;
                }
            }
            false
        }

        pub fn add_custom_pattern(&mut self, pattern: String) {
            self.custom.push(pattern);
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

    /// Compute BLAKE3 hash of a file.
    pub fn hash_file(path: &Path) -> Result<[u8; 32], crate::error::AppError> {
        let content = std::fs::read(path)?;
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
    }

    /// Project-specific configuration.
    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    pub struct ProjectConfig {
        pub ignore: IgnoreConfig,
        pub language_overrides: BTreeMap<String, serde_json::Value>,
    }

    impl Default for ProjectConfig {
        fn default() -> Self {
            Self {
                ignore: IgnoreConfig::default(),
                language_overrides: BTreeMap::new(),
            }
        }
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

        pub fn save(&self, workspace_root: &Path) -> Result<(), crate::error::AppError> {
            let config_dir = workspace_root.join(".architecture-ide");
            std::fs::create_dir_all(&config_dir)?;
            let config_path = config_dir.join("config.ron");
            let content = ron::to_string(self)?;
            std::fs::write(config_path, content)?;
            Ok(())
        }
    }
}

/// Persistence layer - SQLite graph storage.
pub mod persistence {
    use super::*;

    /// Graph database operations.
    pub struct GraphDatabase {
        // Connection pool will be added in Phase 7
        // For now, placeholder
    }

    impl GraphDatabase {
        pub fn new() -> Self {
            Self {}
        }

        pub async fn save_snapshot(&self, _snapshot: &SourceSnapshot, _graph: &ArchitectureGraph) -> Result<(), crate::error::AppError> {
            Err(crate::error::AppError::Internal {
                message: "not implemented - Phase 7".into(),
            })
        }

        pub async fn load_snapshot(&self, _workspace_id: &WorkspaceId, _snapshot_id: &crate::domain::architecture::identifiers::SnapshotId) -> Result<ValidatedSnapshot, crate::error::AppError> {
            Err(crate::error::AppError::Internal {
                message: "not implemented - Phase 7".into(),
            })
        }

        pub async fn list_snapshots(&self, _workspace_id: &WorkspaceId) -> Result<Vec<SourceSnapshot>, crate::error::AppError> {
            Err(crate::error::AppError::Internal {
                message: "not implemented - Phase 7".into(),
            })
        }

        pub async fn delete_snapshot(&self, _snapshot_id: &crate::domain::architecture::identifiers::SnapshotId) -> Result<(), crate::error::AppError> {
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

        pub async fn get_file_hash(&self, _path: &Path) -> Result<Option<[u8; 32]>, crate::error::AppError> {
            Err(crate::error::AppError::Internal {
                message: "not implemented - Phase 7".into(),
            })
        }

        pub async fn set_file_hash(&self, _path: &Path, _hash: [u8; 32]) -> Result<(), crate::error::AppError> {
            Err(crate::error::AppError::Internal {
                message: "not implemented - Phase 7".into(),
            })
        }
    }
}