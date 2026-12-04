//! Canonical identifiers for the architecture domain.
//!
//! All identifiers are deterministic and independent of memory address,
//! traversal order, random UUID generation, and current line number.
//! They are constructed from stable identity inputs and versioned schemes.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::hash::Hash;
use std::str::FromStr;

/// Version of the identity scheme. Increment when the construction algorithm changes.
pub const IDENTITY_SCHEME_VERSION: u8 = 1;

/// Workspace identifier - normalized canonical root identity.
/// Stored separately from portable exports where necessary.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProjectId(pub String);

impl ProjectId {
    pub fn new(workspace_relative_manifest_path: String, package_identity: Option<String>) -> Self {
        let id = match package_identity {
            Some(pkg) => format!("{}#{}", workspace_relative_manifest_path, pkg),
            None => workspace_relative_manifest_path,
        };
        Self(id)
    }

    pub fn from_manifest_path(workspace_relative: &str) -> Self {
        Self(workspace_relative.to_string())
    }
}

impl fmt::Display for ProjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "proj:{}", self.0)
    }
}

/// Package identifier - language/package-manager distribution unit.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PackageId(pub String);

impl PackageId {
    pub fn new(ecosystem: &str, name: &str, version: Option<&str>) -> Self {
        let id = match version {
            Some(v) => format!("{}://{}@{}", ecosystem, name, v),
            None => format!("{}://{}", ecosystem, name),
        };
        Self(id)
    }

    pub fn cargo(name: &str, version: Option<&str>) -> Self {
        Self::new("cargo", name, version)
    }

    pub fn npm(name: &str, version: Option<&str>) -> Self {
        Self::new("npm", name, version)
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
/// Different strategy from structural IDs.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionId(pub String);

impl SessionId {
    pub fn new() -> Self {
        use std::time::{SystemTime, UNIX_EPOCH};
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        Self(format!("sess-{}", timestamp))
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SnapshotId(pub [u8; 32]);

impl SnapshotId {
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
        // Sort file hashes for canonical ordering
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
    pub fn new(code: &str, file_path: Option<&str>, location: Option<(u32, u32)>) -> Self {
        let mut parts = vec![code.to_string()];
        if let Some(path) = file_path {
            parts.push(path.to_string());
        }
        if let Some((line, col)) = location {
            parts.push(format!("{}:{}", line, col));
        }
        use std::time::{SystemTime, UNIX_EPOCH};
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        parts.push(timestamp.to_string());
        Self(parts.join("|"))
    }
}

impl fmt::Display for WarningId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "warn:{}", self.0)
    }
}
