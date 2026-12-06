//! Canonical identifiers for the architecture domain.
//!
//! All identifiers are deterministic and independent of memory address,
//! traversal order, random UUID generation, and current line number.
//! They are constructed from stable identity inputs and versioned schemes.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::hash::Hash;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};

/// Version of the identity scheme. Increment when the construction algorithm changes.
pub const IDENTITY_SCHEME_VERSION: u8 = 1;

/// Workspace identifier - normalized canonical root identity.
/// Stored separately from portable exports where necessary.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct WorkspaceId(pub String);

impl WorkspaceId {
    /// Create a new WorkspaceId from a normalized canonical path.
    pub fn new(normalized_path: String) -> Self {
        Self(normalized_path)
    }

    /// Create from a raw path, normalizing it.
    pub fn from_path(path: &std::path::Path) -> Self {
        use std::path::PathBuf;
        let normalized = PathBuf::from(path)
            .canonicalize()
            .unwrap_or_else(|_| PathBuf::from(path));
        Self(normalized.to_string_lossy().to_string())
    }
}

impl fmt::Display for WorkspaceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ws:{}", self.0)
    }
}

/// Project identifier - normalized workspace-relative manifest path plus package identity.
/// Includes workspace scope to prevent collisions across workspaces.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ProjectId(pub String);

impl ProjectId {
    /// Create a new ProjectId with workspace scope.
    pub fn new(
        workspace_id: &WorkspaceId,
        workspace_relative_manifest_path: String,
        package_identity: Option<String>,
    ) -> Self {
        let id = match package_identity {
            Some(pkg) => format!(
                "{}\0{}#{}\0",
                workspace_id.0, workspace_relative_manifest_path, pkg
            ),
            None => format!("{}\0{}", workspace_id.0, workspace_relative_manifest_path),
        };
        Self(id)
    }

    pub fn from_manifest_path(workspace_id: &WorkspaceId, workspace_relative: &str) -> Self {
        Self(format!("{}\0{}", workspace_id.0, workspace_relative))
    }
}

impl fmt::Display for ProjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "proj:{}", self.0)
    }
}

/// Package identifier - language/package-manager distribution unit.
/// Includes project scope to prevent collisions across projects.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PackageId(pub String);

impl PackageId {
    pub fn new(project_id: &ProjectId, ecosystem: &str, name: &str, version: Option<&str>) -> Self {
        let id = match version {
            Some(v) => format!("{}\0{}://{}@{}\0", project_id.0, ecosystem, name, v),
            None => format!("{}\0{}://{}\0", project_id.0, ecosystem, name),
        };
        Self(id)
    }

    pub fn cargo(project_id: &ProjectId, name: &str, version: Option<&str>) -> Self {
        Self::new(project_id, "cargo", name, version)
    }

    pub fn npm(project_id: &ProjectId, name: &str, version: Option<&str>) -> Self {
        Self::new(project_id, "npm", name, version)
    }
}

impl fmt::Display for PackageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "pkg:{}", self.0)
    }
}

/// Node identifier - deterministic digest over versioned canonical identity string.
/// Uses BLAKE3 for content-addressable identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NodeId(pub [u8; 32]);

impl NodeId {
    /// Create a new NodeId from a canonical identity string.
    /// The string should include: scheme version, node kind, workspace, project, package, qualified path.
    pub fn from_canonical_identity(identity: &str) -> Self {
        use blake3::Hasher;
        let mut hasher = Hasher::new();
        hasher.update(&IDENTITY_SCHEME_VERSION.to_le_bytes());
        hasher.update(identity.as_bytes());
        let hash = hasher.finalize();
        Self(*hash.as_bytes())
    }

    /// Create from raw bytes (for deserialization).
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Get the raw bytes.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Hex representation for diagnostics.
    pub fn hex(&self) -> String {
        hex::encode(self.0)
    }

    /// Short hex for display (first 16 chars).
    pub fn short_hex(&self) -> String {
        hex::encode(&self.0[..8])
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "node:{}", self.short_hex())
    }
}

impl FromStr for NodeId {
    type Err = hex::FromHexError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bytes = hex::decode(s)?;
        if bytes.len() != 32 {
            return Err(hex::FromHexError::InvalidStringLength);
        }
        let mut arr = [0u8; 32];
        arr.copy_from_slice(&bytes);
        Ok(Self(arr))
    }
}

/// Edge identifier - deterministic digest over source, target, and kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EdgeId(pub [u8; 32]);

impl EdgeId {
    pub fn from_parts(source: NodeId, target: NodeId, kind: &str) -> Self {
        use blake3::Hasher;
        let mut hasher = Hasher::new();
        hasher.update(&IDENTITY_SCHEME_VERSION.to_le_bytes());
        hasher.update(source.as_bytes());
        hasher.update(target.as_bytes());
        hasher.update(kind.as_bytes());
        let hash = hasher.finalize();
        Self(*hash.as_bytes())
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn hex(&self) -> String {
        hex::encode(self.0)
    }

    pub fn short_hex(&self) -> String {
        hex::encode(&self.0[..8])
    }
}

impl fmt::Display for EdgeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "edge:{}", self.short_hex())
    }
}

impl FromStr for EdgeId {
    type Err = hex::FromHexError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bytes = hex::decode(s)?;
        if bytes.len() != 32 {
            return Err(hex::FromHexError::InvalidStringLength);
        }
        let mut arr = [0u8; 32];
        arr.copy_from_slice(&bytes);
        Ok(Self(arr))
    }
}

/// Session identifier - transient identity for indexing sessions.
/// Different strategy from structural IDs. Uses atomic counter + process start time.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionId(pub String);

impl SessionId {
    pub fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        use std::time::{SystemTime, UNIX_EPOCH};
        let start_time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let count = COUNTER.fetch_add(1, Ordering::Relaxed);
        Self(format!("sess-{:x}-{:x}", start_time, count))
    }

    pub fn from_string(s: String) -> Self {
        Self(s)
    }
}

impl Default for SessionId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Snapshot identifier - deterministic over workspace, file inventory, and analyzer metadata.
/// Includes: workspace identity, normalized file paths, file hashes, classifications,
/// admission states, effective config hash, indexer/adapter versions, snapshot schema version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SnapshotId(pub [u8; 32]);

impl SnapshotId {
    /// Create a SnapshotId from canonical snapshot manifest.
    /// The manifest should include all inputs that affect the analysis result.
    pub fn from_manifest(
        workspace: &WorkspaceId,
        file_entries: &[(String, [u8; 32], u8, bool)], // (path, hash, classification, admitted)
        config_hash: [u8; 32],
        analyzer_version: &str,
        adapter_versions: &[(String, String)], // (adapter_id, version)
        schema_version: u32,
    ) -> Self {
        use blake3::Hasher;
        let mut hasher = Hasher::new();
        hasher.update(&IDENTITY_SCHEME_VERSION.to_le_bytes());
        hasher.update(workspace.0.as_bytes());
        hasher.update(&config_hash);
        hasher.update(analyzer_version.as_bytes());
        hasher.update(&schema_version.to_le_bytes());

        // Sort file entries by path for canonical ordering
        let mut sorted = file_entries.to_vec();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        for (path, hash, classification, admitted) in sorted {
            hasher.update(path.as_bytes());
            hasher.update(&hash);
            hasher.update(&[classification]);
            hasher.update(&[admitted as u8]);
        }

        // Sort adapter versions by adapter_id for canonical ordering
        let mut sorted_adapters = adapter_versions.to_vec();
        sorted_adapters.sort_by(|a, b| a.0.cmp(&b.0));
        for (adapter_id, version) in sorted_adapters {
            hasher.update(adapter_id.as_bytes());
            hasher.update(version.as_bytes());
        }

        let hash = hasher.finalize();
        Self(*hash.as_bytes())
    }

    /// Legacy method for backward compatibility - will be removed.
    #[deprecated(note = "Use from_manifest instead")]
    pub fn from_parts(
        workspace: &WorkspaceId,
        file_hashes: &[[u8; 32]],
        analyzer_version: &str,
    ) -> Self {
        use blake3::Hasher;
        let mut hasher = Hasher::new();
        hasher.update(&IDENTITY_SCHEME_VERSION.to_le_bytes());
        hasher.update(workspace.0.as_bytes());
        hasher.update(analyzer_version.as_bytes());
        let mut sorted = file_hashes.to_vec();
        sorted.sort();
        for h in sorted {
            hasher.update(&h);
        }
        let hash = hasher.finalize();
        Self(*hash.as_bytes())
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn hex(&self) -> String {
        hex::encode(self.0)
    }

    pub fn short_hex(&self) -> String {
        hex::encode(&self.0[..8])
    }
}

impl fmt::Display for SnapshotId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "snap:{}", self.short_hex())
    }
}

/// Warning identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WarningId(pub String);

impl WarningId {
    /// Deterministic warning identity derived from the warning's own content.
    ///
    /// Inputs are the warning code token, the workspace-relative file path, the
    /// source location, the subject and the message, encoded under
    /// [`IDENTITY_SCHEME_VERSION`]. Wall-clock time, memory addresses, traversal
    /// order and process state are never inputs, so exporting the same diagnostics
    /// twice yields the same identities. Each part is length-prefixed, so a path or
    /// message that contains the separator cannot collide with another warning.
    pub fn from_content(
        code: &str,
        file_path: Option<&str>,
        location: Option<(u32, u32)>,
        subject: &str,
        message: &str,
    ) -> Self {
        let location = location
            .map(|(line, column)| format!("{}:{}", line, column))
            .unwrap_or_default();
        let mut canonical = format!("v{}", IDENTITY_SCHEME_VERSION);
        for part in [
            code,
            file_path.unwrap_or_default(),
            &location,
            subject,
            message,
        ] {
            canonical.push('|');
            canonical.push_str(&part.len().to_string());
            canonical.push(':');
            canonical.push_str(part);
        }
        Self(canonical)
    }
}

impl fmt::Display for WarningId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "warn:{}", self.0)
    }
}
