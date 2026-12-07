//! Canonical identifiers for the architecture domain.
//!
//! No identifier is derived here. The structural identifiers — node, edge, warning,
//! snapshot — are digests produced by `architecture-ir` from primitives-only inputs
//! and wrapped through the `from_bytes` seam; the session identifier is not
//! content-derived at all and is generated at the boundary, because it identifies an
//! event rather than a structural fact.
//!
//! The types in this module never derive their own identity, and this crate
//! contains no hashing code at all: the derivation lives in `architecture-ir`,
//! which is a leaf this crate must not depend on (DR-001 forbids the edge in both
//! directions). Callers derive there from primitives-only inputs and hand the
//! result to the `from_bytes` seam here, for example
//! `NodeId::from_bytes(architecture_ir::identity::node_id(&input).into())` or
//! `WarningId(architecture_ir::identity::warning_id(&input))`.
//!
//! Hexadecimal parsing is a small hand-written lowercase codec, so the crate needs
//! no external hexadecimal dependency.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::hash::Hash;
use std::str::FromStr;

/// Number of bytes in a digest-backed identifier.
const DIGEST_BYTES: usize = 32;

/// Length of the hexadecimal form of a digest-backed identifier.
const DIGEST_HEX_LENGTH: usize = DIGEST_BYTES * 2;

/// Error returned when a hexadecimal identifier string cannot be parsed.
///
/// The semantics are the ones the crate had with its former hexadecimal
/// dependency: exactly [`DIGEST_HEX_LENGTH`] characters, both letter cases
/// accepted, wrong length and non-hexadecimal characters rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdParseError {
    /// The string is not exactly 64 characters long.
    InvalidLength {
        /// Byte length of the rejected string.
        length: usize,
    },
    /// The string contains a byte that is not a hexadecimal digit.
    InvalidHexDigit {
        /// Byte offset of the offending character.
        index: usize,
        /// The offending byte.
        byte: u8,
    },
}

impl fmt::Display for IdParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IdParseError::InvalidLength { length } => write!(
                formatter,
                "an identifier is {DIGEST_HEX_LENGTH} hexadecimal characters, got {length}"
            ),
            IdParseError::InvalidHexDigit { index, byte } => write!(
                formatter,
                "invalid hexadecimal digit at byte {index}: {byte:#04x}"
            ),
        }
    }
}

impl std::error::Error for IdParseError {}

/// Lowercase hexadecimal encoding of a byte slice.
fn encode_lower_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";

    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(DIGITS[usize::from(byte >> 4)] as char);
        encoded.push(DIGITS[usize::from(byte & 0x0f)] as char);
    }
    encoded
}

/// Decode one digest out of a 64-character hexadecimal string.
fn decode_digest_hex(value: &str) -> Result<[u8; DIGEST_BYTES], IdParseError> {
    let bytes = value.as_bytes();
    if bytes.len() != DIGEST_HEX_LENGTH {
        return Err(IdParseError::InvalidLength {
            length: bytes.len(),
        });
    }

    let mut digest = [0u8; DIGEST_BYTES];
    for index in 0..DIGEST_BYTES {
        let high = decode_hex_digit(bytes[index * 2], index * 2)?;
        let low = decode_hex_digit(bytes[index * 2 + 1], index * 2 + 1)?;
        digest[index] = (high << 4) | low;
    }
    Ok(digest)
}

/// Decode one hexadecimal digit, accepting both letter cases.
fn decode_hex_digit(byte: u8, index: usize) -> Result<u8, IdParseError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(IdParseError::InvalidHexDigit { index, byte }),
    }
}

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
/// The digest is derived by `architecture-ir`; this crate only stores and formats it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NodeId(pub [u8; 32]);

impl NodeId {
    /// Create from raw bytes (the seam a derived digest enters through).
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Get the raw bytes.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Hex representation for diagnostics.
    pub fn hex(&self) -> String {
        encode_lower_hex(&self.0)
    }

    /// Short hex for display (first 16 chars).
    pub fn short_hex(&self) -> String {
        encode_lower_hex(&self.0[..8])
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "node:{}", self.short_hex())
    }
}

impl FromStr for NodeId {
    type Err = IdParseError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        decode_digest_hex(s).map(Self)
    }
}

/// Edge identifier - deterministic digest over source, target, and kind.
/// The digest is derived by `architecture-ir`; this crate only stores and formats it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EdgeId(pub [u8; 32]);

impl EdgeId {
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn hex(&self) -> String {
        encode_lower_hex(&self.0)
    }

    pub fn short_hex(&self) -> String {
        encode_lower_hex(&self.0[..8])
    }
}

impl fmt::Display for EdgeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "edge:{}", self.short_hex())
    }
}

impl FromStr for EdgeId {
    type Err = IdParseError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        decode_digest_hex(s).map(Self)
    }
}

/// Session identifier - transient identity for indexing sessions.
///
/// Different strategy from the structural ids, deliberately: a session is an event
/// rather than a structural fact, so two sessions over the same workspace must stay
/// distinguishable and this identity is *not* content-derived. It is therefore not
/// derived here either — the boundary generates the unique string and hands it to
/// [`SessionId::from_string`], exactly as it hands over an instant. This crate reads
/// no clock and invents no session identity.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionId(pub String);

impl SessionId {
    /// Wrap a session string generated at the boundary.
    pub fn from_string(s: String) -> Self {
        Self(s)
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
/// The digest is derived by `architecture-ir`; this crate only stores and formats it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SnapshotId(pub [u8; 32]);

impl SnapshotId {
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn hex(&self) -> String {
        encode_lower_hex(&self.0)
    }

    pub fn short_hex(&self) -> String {
        encode_lower_hex(&self.0[..8])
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

impl fmt::Display for WarningId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "warn:{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The digest-backed identifiers format as lowercase hex without an external
    /// hexadecimal crate, and `short_hex` is the first eight bytes.
    #[test]
    fn test_node_id_hex_round_trip_accepts_both_letter_cases() {
        let id = NodeId::from_bytes([0xab; 32]);
        let hex = id.hex();

        assert_eq!(hex, "ab".repeat(32));
        assert_eq!(id.short_hex(), "ab".repeat(8));
        assert_eq!(id.to_string(), format!("node:{}", id.short_hex()));
        assert_eq!(*id.as_bytes(), [0xab; 32]);

        assert_eq!(hex.parse::<NodeId>().unwrap(), id);
        assert_eq!(hex.to_uppercase().parse::<NodeId>().unwrap(), id);
    }

    /// `EdgeId` parses through the same hand-written codec.
    #[test]
    fn test_edge_id_hex_round_trip_accepts_both_letter_cases() {
        let id = EdgeId::from_bytes([0x0f; 32]);
        let hex = id.hex();

        assert_eq!(hex, "0f".repeat(32));
        assert_eq!(id.short_hex(), "0f".repeat(8));
        assert_eq!(id.to_string(), format!("edge:{}", id.short_hex()));

        assert_eq!(hex.parse::<EdgeId>().unwrap(), id);
        assert_eq!(hex.to_uppercase().parse::<EdgeId>().unwrap(), id);
    }

    /// A wrong length is rejected, never truncated or zero-padded.
    #[test]
    fn test_node_id_from_str_rejects_wrong_length() {
        assert_eq!(
            "ab".repeat(31).parse::<NodeId>(),
            Err(IdParseError::InvalidLength { length: 62 })
        );
        assert_eq!(
            "ab".repeat(33).parse::<NodeId>(),
            Err(IdParseError::InvalidLength { length: 66 })
        );
        assert_eq!(
            "a".repeat(63).parse::<NodeId>(),
            Err(IdParseError::InvalidLength { length: 63 })
        );
        assert_eq!(
            "".parse::<NodeId>(),
            Err(IdParseError::InvalidLength { length: 0 })
        );
    }

    /// A non-hexadecimal character is rejected and its offset is reported.
    #[test]
    fn test_node_id_from_str_rejects_non_hex() {
        assert_eq!(
            "zz".repeat(32).parse::<NodeId>(),
            Err(IdParseError::InvalidHexDigit {
                index: 0,
                byte: b'z'
            })
        );

        let mut almost = "ab".repeat(32);
        almost.replace_range(63..64, "g");
        assert_eq!(
            almost.parse::<NodeId>(),
            Err(IdParseError::InvalidHexDigit {
                index: 63,
                byte: b'g'
            })
        );
    }

    /// `EdgeId` rejects both failure modes with the same semantics.
    #[test]
    fn test_edge_id_from_str_rejects_wrong_length_and_non_hex() {
        assert_eq!(
            "ab".repeat(31).parse::<EdgeId>(),
            Err(IdParseError::InvalidLength { length: 62 })
        );
        assert_eq!(
            "zz".repeat(32).parse::<EdgeId>(),
            Err(IdParseError::InvalidHexDigit {
                index: 0,
                byte: b'z'
            })
        );
    }

    /// The parse error is a displayable, chainable standard error.
    #[test]
    fn test_id_parse_error_is_a_standard_error() {
        let error = "ab".repeat(31).parse::<NodeId>().unwrap_err();

        assert_eq!(
            error.to_string(),
            "an identifier is 64 hexadecimal characters, got 62"
        );
        assert!(std::error::Error::source(&error).is_none());
    }
}
