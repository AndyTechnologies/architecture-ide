//! Workspace domain - workspace-level entities and operations.

use crate::domain::architecture::identifiers::WorkspaceId;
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
    pub created_at: chrono::DateTime<chrono::Utc>,
    /// Last indexed timestamp.
    pub last_indexed_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Reference to a project within a workspace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(dead_code, reason = "api")]
pub struct ProjectRef {
    pub id: crate::domain::architecture::identifiers::ProjectId,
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
    #[allow(dead_code, reason = "api")]
    pub fn new(root_path: PathBuf) -> Self {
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
            created_at: chrono::Utc::now(),
            last_indexed_at: None,
        }
    }

    #[allow(dead_code, reason = "api")]
    pub fn add_project(&mut self, project_ref: ProjectRef) {
        self.projects.push(project_ref);
    }
}
