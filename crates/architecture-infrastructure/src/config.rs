//! Configuration management.

use directories::ProjectDirs;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use architecture_domain::IgnoreConfig;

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
