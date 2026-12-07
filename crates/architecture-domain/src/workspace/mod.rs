//! Workspace domain - workspace-level entities and operations.

use crate::architecture::identifiers::WorkspaceId;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// File classification for snapshots and processing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum FileClassification {
    SourceCode = 1,
    Manifest = 2,
    ProjectConfiguration = 3,
    IgnoreConfiguration = 4,
    OtherText = 5,
    Binary = 6,
    Unsupported = 7,
    Oversized = 8,
    Unreadable = 9,
}

/// Workspace entity - represents a filesystem root opened as one UI tab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(dead_code, reason = "api")]
pub struct Workspace {
    /// Unique identifier.
    pub id: WorkspaceId,
    /// Canonical filesystem path.
    pub root_path: PathBuf,
    /// Display name (defaults to directory name).
    pub name: String,
    /// Whether this workspace is currently open/active.
    pub is_active: bool,
    /// Projects discovered in this workspace.
    pub projects: Vec<ProjectRef>,
    /// Global ignore configuration.
    pub ignore_config: IgnoreConfig,
    /// Created timestamp.
    pub created_at: Timestamp,
    /// Last indexed timestamp.
    pub last_indexed_at: Option<Timestamp>,
}

/// Reference to a project within a workspace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(dead_code, reason = "api")]
pub struct ProjectRef {
    pub id: crate::architecture::identifiers::ProjectId,
    pub name: String,
    pub manifest_path: String,
}

/// Ignore configuration for a workspace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(dead_code, reason = "api")]
pub struct IgnoreConfig {
    /// Use .gitignore rules.
    pub use_gitignore: bool,
    /// Use .ignore rules.
    pub use_ignore: bool,
    /// Use .archide.ignore rules.
    pub use_archide_ignore: bool,
    /// Custom patterns.
    pub custom_patterns: Vec<String>,
}

impl Default for IgnoreConfig {
    fn default() -> Self {
        Self {
            use_gitignore: true,
            use_ignore: true,
            use_archide_ignore: true,
            custom_patterns: Vec::new(),
        }
    }
}

/// The per-user application configuration.
///
/// The same four values `architecture.v1.GlobalConfiguration` carries on the wire and
/// the document `architecture-infrastructure` persists as RON: the domain owns the
/// shape and the defaults, the adapter owns where the document lives and how it is
/// encoded. A missing document and a default document mean the same thing, which is
/// why [`Default`] is part of the contract and not a convenience.
///
/// The value type lives here rather than in `architecture-infrastructure` because the
/// application reads and writes it through a port, and application may not name an
/// infrastructure type (S1, log entry L35).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalConfig {
    /// Maximum file size to process, in bytes.
    pub max_file_size: usize,
    /// Worker threads; `0` means "decide automatically".
    pub default_worker_threads: usize,
    /// Whether parsing reuses the incremental cache.
    pub enable_incremental_parsing: bool,
    /// Where the parse cache lives; `None` means no cache directory is configured.
    pub cache_directory: Option<PathBuf>,
}

impl Default for GlobalConfig {
    fn default() -> Self {
        Self {
            // 10 MiB, the value every phase before F6c used.
            max_file_size: 10 * 1024 * 1024,
            default_worker_threads: 0,
            enable_incremental_parsing: false,
            cache_directory: None,
        }
    }
}

/// Default .archide.ignore content generated when absent.
#[allow(dead_code, reason = "api")]
pub const DEFAULT_ARCHIDE_IGNORE: &str = r#"# architecture-ide ignore file
# This file is generated once and then owned by the user.
# Do not regenerate automatically.

# Build outputs
/target
/build
/dist
/out
*.o
*.so
*.dylib
*.dll

# Package managers
/node_modules
/.pnpm-store
/.yarn/cache
/Cargo.lock

# IDE/Editor
/.idea
/.vscode
/*.swp
*.swo
*~

# OS
.DS_Store
Thumbs.db

# Logs
*.log
/logs

# Test outputs
/coverage
/.nyc_output

# Generated
*.generated.rs
"#;

impl Workspace {
    /// Open a filesystem root as a workspace, created at the given instant.
    ///
    /// The instant is an input, never read here: this crate holds no clock, so a
    /// workspace is a pure function of what the caller supplies. Whoever reads
    /// the wall clock converts it to a [`Timestamp`] before calling.
    #[allow(dead_code, reason = "api")]
    pub fn new(root_path: PathBuf, created_at: Timestamp) -> Self {
        let name = root_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("workspace")
            .to_string();

        let canonical = root_path
            .canonicalize()
            .unwrap_or_else(|_| root_path.clone());
        let id = WorkspaceId::from_path(&canonical);

        Self {
            id,
            root_path: canonical,
            name,
            is_active: true,
            projects: Vec::new(),
            ignore_config: IgnoreConfig::default(),
            created_at,
            last_indexed_at: None,
        }
    }

    #[allow(dead_code, reason = "api")]
    pub fn add_project(&mut self, project_ref: ProjectRef) {
        self.projects.push(project_ref);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The instant is an input, never read from an ambient clock, so two
    /// workspaces built from the same inputs are equal.
    #[test]
    fn test_workspace_built_twice_from_the_same_timestamp_is_equal() {
        let root = std::env::temp_dir();
        let created_at = Timestamp::from_millis(1_700_000_000_000);

        let first = Workspace::new(root.clone(), created_at);
        let second = Workspace::new(root, created_at);

        assert_eq!(first, second);
        assert_eq!(first.created_at, created_at);
        assert_eq!(first.last_indexed_at, None);
    }

    /// The defaults are part of the contract: a caller that reads a configuration
    /// that was never written gets these four values, and they are the ones every
    /// phase before F6c used.
    #[test]
    fn test_global_config_defaults_are_the_documented_ones() {
        let config = GlobalConfig::default();

        assert_eq!(config.max_file_size, 10 * 1024 * 1024);
        assert_eq!(
            config.default_worker_threads, 0,
            "0 means the pipeline decides the thread count"
        );
        assert!(!config.enable_incremental_parsing);
        assert_eq!(config.cache_directory, None);

        // Equal by value, so a configuration that travelled through an adapter
        // compares equal to the one that was written.
        assert_eq!(config, GlobalConfig::default());
    }
}
