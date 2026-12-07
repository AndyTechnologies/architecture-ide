//! Configuration management.
//!
//! Two configuration documents live in this module: the per-user one, whose value type
//! is [`architecture_domain::GlobalConfig`], and the per-project one stored under a
//! workspace root. This module owns where each is stored, its RON encoding and the
//! translation between the domain values and the documents; it defines neither value
//! type's business shape.
//!
//! # Why `GlobalConfig` is re-exported and not defined here
//!
//! Until F6c this module owned a second, structurally identical `GlobalConfig` struct
//! with its own `load`, `save` and `hash` inherent methods. The type moved to
//! `architecture-domain` because the application reads and writes it through a port and
//! may not name an infrastructure type (S1), and because the gRPC transport serves the
//! same scope. What is left here is [`GlobalConfigStore`] — the adapter for the
//! application's `GlobalConfigStore` port — plus [`hash_global_config`], the content
//! hash the indexing pipeline stamps into a snapshot. The two definitions were not kept
//! side by side: there is one `GlobalConfig` in the workspace, the domain one, and this
//! module re-exports it.
//!
//! The document did not change with the move. The domain type declares the same four
//! fields in the same order with the same types, so RON produces the same bytes and
//! [`hash_global_config`] produces the same digest as the old `hash()` did. Both facts
//! are pinned by tests, because the digest feeds snapshot identity: if it moved, every
//! snapshot identifier would move with it.

use directories::ProjectDirs;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use architecture_application::ports::{GlobalConfigStore as GlobalConfigStorePort, PortError};
use architecture_domain::IgnoreConfig;

pub use architecture_domain::GlobalConfig;

use crate::error::AppError;

/// The file name of the per-user document inside the platform configuration directory.
const GLOBAL_CONFIG_FILE: &str = "config.ron";

/// The per-user document's platform location, when the platform has one.
fn platform_config_path() -> Option<PathBuf> {
    ProjectDirs::from("com", "tech", "architecture-ide")
        .map(|dirs| dirs.config_dir().join(GLOBAL_CONFIG_FILE))
}

/// The per-user configuration document, as the application's `GlobalConfigStore` port.
///
/// The port is the only API: the application services read and write through it, so no
/// caller reaches the filesystem on its own. Two constructors, and the difference is
/// where the document lives, not what it contains:
///
/// - [`Self::platform`] is the product path — the configuration directory the platform
///   reports for this user;
/// - [`Self::at`] is an explicit document path, which is what a test uses so it never
///   touches the real configuration directory.
pub struct GlobalConfigStore {
    config_path: Option<PathBuf>,
}

impl GlobalConfigStore {
    /// The per-user document in the platform configuration directory.
    pub fn platform() -> Self {
        Self {
            config_path: platform_config_path(),
        }
    }

    /// The per-user document at an explicit path.
    ///
    /// The path is the document itself (`…/config.ron`), not its directory, so the
    /// caller decides the whole location. Tests use this to keep every byte they write
    /// inside a temporary directory.
    pub fn at(config_path: PathBuf) -> Self {
        Self {
            config_path: Some(config_path),
        }
    }

    /// A platform that reports no configuration directory at all.
    ///
    /// The state itself is reachable in production, through [`Self::platform`] on a host
    /// with no home directory; this constructor exists so a test can produce it without
    /// one. Reading answers the defaults, which is the same fact as a document that was
    /// never written; writing is refused rather than reported as a success, because a
    /// save that stores nothing and answers `Ok` would make "save then read" a lie. The
    /// pre-F6c adapter returned `Ok` for that write; the change is deliberate and
    /// recorded in log entry L35.
    #[cfg(test)]
    fn without_directory() -> Self {
        Self { config_path: None }
    }

    /// Read the document. A document that does not exist is the defaults.
    fn read(&self) -> Result<GlobalConfig, AppError> {
        let Some(config_path) = &self.config_path else {
            return Ok(GlobalConfig::default());
        };
        if !config_path.exists() {
            return Ok(GlobalConfig::default());
        }
        let content = std::fs::read_to_string(config_path)?;
        Ok(ron::from_str(&content)?)
    }

    /// Write the document, creating its directory when needed.
    fn write(&self, config: &GlobalConfig) -> Result<(), AppError> {
        let Some(config_path) = &self.config_path else {
            return Err(AppError::Internal {
                message: "this platform reports no configuration directory".to_string(),
            });
        };
        if let Some(directory) = config_path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        let content = ron::to_string(config)?;
        std::fs::write(config_path, content)?;
        Ok(())
    }
}

impl GlobalConfigStorePort for GlobalConfigStore {
    fn load(&self) -> Result<GlobalConfig, PortError> {
        self.read().map_err(port_error)
    }

    fn save(&self, config: GlobalConfig) -> Result<(), PortError> {
        self.write(&config).map_err(port_error)
    }
}

/// The deterministic content hash of a per-user configuration.
///
/// This is the value the indexing pipeline stamps into a snapshot and cache key. It
/// hashes the canonical RON encoding, so it moves only when the document's content
/// moves — not when the struct is redefined with the same fields in the same order,
/// which is exactly what the move to the domain did. The digest of the default
/// configuration is pinned by a test.
pub fn hash_global_config(config: &GlobalConfig) -> [u8; 32] {
    use blake3::Hasher;
    let mut hasher = Hasher::new();
    let canonical = ron::to_string(config).unwrap_or_default();
    hasher.update(canonical.as_bytes());
    *hasher.finalize().as_bytes()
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

/// Turn a layer error into the port's error, keeping its message verbatim.
fn port_error(error: AppError) -> PortError {
    PortError::new(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The digest of the default configuration, captured from the pre-move
    /// implementation (`GlobalConfig::default().hash()`, F6c reconnaissance) and pinned
    /// here so the move to the domain cannot silently change snapshot identity.
    const DEFAULT_CONFIG_HASH: &str =
        "2e6911b24385271e9bbff954c9c877344d149f98599e67e8dbcd80f60808899f";

    /// The RON document of the default configuration, captured before the move. A field
    /// renamed, reordered or retyped by the move would change these bytes, and every
    /// configuration already on disk would stop parsing.
    const DEFAULT_CONFIG_RON: &str = "(max_file_size:10485760,default_worker_threads:0,\
enable_incremental_parsing:false,cache_directory:None)";

    fn hex(digest: [u8; 32]) -> String {
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// The content hash of the default configuration is the value it was before the type
    /// moved to the domain.
    #[test]
    fn test_the_default_configuration_hash_is_unchanged_by_the_move() {
        assert_eq!(
            hex(hash_global_config(&GlobalConfig::default())),
            DEFAULT_CONFIG_HASH
        );
    }

    /// The stored document is unchanged: same fields, same order, same encoding.
    #[test]
    fn test_the_stored_encoding_of_the_default_configuration_is_unchanged() {
        assert_eq!(
            ron::to_string(&GlobalConfig::default()).unwrap(),
            DEFAULT_CONFIG_RON
        );
    }

    /// A document that was never written is the defaults, exactly as a project
    /// configuration without a file is.
    #[test]
    fn test_a_missing_document_is_the_defaults() {
        let directory = tempfile::TempDir::new().unwrap();
        let store = GlobalConfigStore::at(directory.path().join("config.ron"));

        assert_eq!(store.load().unwrap(), GlobalConfig::default());
        assert!(
            !directory.path().join("config.ron").exists(),
            "reading must not create the document"
        );
    }

    /// A saved document reads back, including the cache directory's explicit presence,
    /// and the parent directory is created when it is missing.
    #[test]
    fn test_a_saved_document_reads_back() {
        let directory = tempfile::TempDir::new().unwrap();
        let store = GlobalConfigStore::at(directory.path().join("nested").join("config.ron"));

        let config = GlobalConfig {
            max_file_size: 4_096,
            default_worker_threads: 3,
            enable_incremental_parsing: true,
            cache_directory: Some(PathBuf::from("/tmp/architecture-ide-cache")),
        };
        store.save(config.clone()).unwrap();

        assert_eq!(store.load().unwrap(), config);

        // Explicit absence of the cache directory survives a round trip too.
        store
            .save(GlobalConfig {
                cache_directory: None,
                ..config
            })
            .unwrap();
        assert_eq!(
            store.load().unwrap().cache_directory,
            None,
            "no cache directory is a fact, not an empty string"
        );
    }

    /// An unreadable document is an explicit error; it is never silently replaced by
    /// the defaults, because that would hide a corrupt file behind a plausible one.
    #[test]
    fn test_a_corrupt_document_is_an_error() {
        let directory = tempfile::TempDir::new().unwrap();
        let path = directory.path().join("config.ron");
        std::fs::write(&path, "this is not ron").unwrap();
        let store = GlobalConfigStore::at(path);

        let error = store.load().expect_err("a corrupt document is an error");
        assert!(
            error.message().contains("ron"),
            "the adapter's own message is kept verbatim: {}",
            error.message()
        );
    }

    /// A platform that reports no configuration directory answers the defaults when
    /// reading and refuses to pretend it stored anything when writing.
    #[test]
    fn test_a_platform_without_a_configuration_directory_cannot_store() {
        let store = GlobalConfigStore::without_directory();

        assert_eq!(store.load().unwrap(), GlobalConfig::default());
        let error = store
            .save(GlobalConfig::default())
            .expect_err("a write that stores nothing must not report success");
        assert!(
            error.message().contains("no configuration directory"),
            "unexpected message: {}",
            error.message()
        );
    }
}
