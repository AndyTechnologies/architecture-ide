//! Canonical identity derivation.
//!
//! Every function takes a primitives-only input struct and returns a raw
//! [`Digest`] — or, for warnings, the canonical content string. **No domain type
//! appears in a signature**: the caller maps the canonical material of its own
//! model, field by field, into these structs, derives here, and wraps the result
//! in its own identifier type. That is what keeps the edge between the domain and
//! this crate absent in both directions (DR-001).
//!
//! The enum tokens (`kind`) are plain `&str` on purpose: the enum lives in the
//! model crate and freezes its token with its own test, so renaming a variant can
//! never silently change an identity. The edge token is `dependson`, not the serde
//! `depends_on` — see [`EdgeIdentity::kind`].

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Version of the identity scheme. Increment when the construction algorithm changes.
pub const IDENTITY_SCHEME_VERSION: u8 = 1;

/// A raw 32-byte BLAKE3 identity digest.
///
/// This is the transfer type of the derivation: it names no model and converts to
/// the raw bytes each model's identifier newtype is built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Digest(pub [u8; 32]);

impl Digest {
    /// Wrap raw digest bytes.
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Borrow the raw digest bytes.
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Lowercase hexadecimal representation for diagnostics.
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }

    /// Short lowercase hexadecimal representation (first 8 bytes).
    pub fn short_hex(&self) -> String {
        hex::encode(&self.0[..8])
    }
}

impl From<Digest> for [u8; 32] {
    fn from(digest: Digest) -> Self {
        digest.0
    }
}

impl From<[u8; 32]> for Digest {
    fn from(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.to_hex())
    }
}

impl FromStr for Digest {
    type Err = DigestHexError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let bytes = hex::decode(value)?;
        let length = bytes.len();
        let digest: [u8; 32] = bytes
            .try_into()
            .map_err(|_| DigestHexError::InvalidLength { bytes: length })?;
        Ok(Self(digest))
    }
}

/// Error returned when a hexadecimal digest string cannot be decoded.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum DigestHexError {
    /// The decoded value is not exactly 32 bytes (64 hexadecimal characters).
    #[error("a digest is 32 bytes (64 hexadecimal characters), got {bytes} bytes")]
    InvalidLength {
        /// Number of bytes the rejected string decoded to.
        bytes: usize,
    },
    /// The string is not hexadecimal.
    #[error("invalid hexadecimal digest: {0}")]
    InvalidHex(#[from] hex::FromHexError),
}

// ---------------------------------------------------------------------------
// Node identity
// ---------------------------------------------------------------------------

/// Canonical identity inputs of an architecture node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeIdentity<'a> {
    /// Canonical token of the node kind; the model that owns the enum freezes it.
    pub kind: &'a str,
    /// Display name of the node.
    pub name: &'a str,
    /// Qualified name, when the node has one.
    pub qualified_name: Option<&'a str>,
    /// Normalized canonical workspace root identity.
    pub workspace: &'a str,
    /// Project identity, when the node belongs to a project.
    pub project: Option<&'a str>,
    /// Package identity, when the node belongs to a package.
    pub package: Option<&'a str>,
}

/// Deterministic identity of an architecture node.
///
/// Inputs are the node kind token, the workspace, the display name and, when
/// present, the qualified name, the project and the package. Memory address,
/// traversal order and line numbers are never inputs.
pub fn node_id(input: &NodeIdentity<'_>) -> Digest {
    let identity = node_canonical_identity(input);
    let mut hasher = blake3::Hasher::new();
    hasher.update(&IDENTITY_SCHEME_VERSION.to_le_bytes());
    hasher.update(identity.as_bytes());
    Digest(*hasher.finalize().as_bytes())
}

/// Canonical identity string of a node: scheme version, kind, workspace, display
/// name and the optional qualified name, project and package, joined with `|`.
fn node_canonical_identity(input: &NodeIdentity<'_>) -> String {
    let mut parts = vec![
        format!("v{}", IDENTITY_SCHEME_VERSION),
        input.kind.to_string(),
        input.workspace.to_string(),
        input.name.to_string(),
    ];
    if let Some(qualified_name) = input.qualified_name {
        parts.push(qualified_name.to_string());
    }
    if let Some(project) = input.project {
        parts.push(project.to_string());
    }
    if let Some(package) = input.package {
        parts.push(package.to_string());
    }
    parts.join("|")
}

// ---------------------------------------------------------------------------
// Edge identity
// ---------------------------------------------------------------------------

/// Canonical identity inputs of an architecture edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeIdentity<'a> {
    /// Raw digest of the source node.
    pub source: [u8; 32],
    /// Raw digest of the target node.
    pub target: [u8; 32],
    /// Canonical token of the edge kind.
    ///
    /// The token is the one the pre-relocation implementation produced with
    /// `format!("{:?}", kind).to_lowercase()`, so `DependsOn` arrives here as
    /// `dependson` and **not** as the serde snake_case `depends_on`. Passing the
    /// serialized form would change every edge identity in the workspace.
    pub kind: &'a str,
}

/// Deterministic identity of an architecture edge.
///
/// Inputs are the source digest, the target digest and the caller's canonical
/// edge-kind token.
pub fn edge_id(input: &EdgeIdentity<'_>) -> Digest {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&IDENTITY_SCHEME_VERSION.to_le_bytes());
    hasher.update(&input.source);
    hasher.update(&input.target);
    hasher.update(input.kind.as_bytes());
    Digest(*hasher.finalize().as_bytes())
}

// ---------------------------------------------------------------------------
// Snapshot identity
// ---------------------------------------------------------------------------

/// Canonical identity inputs of one snapshot file entry.
///
/// Only the four fields that participate in identity are held here: the path, the
/// content hash, the classification discriminant and the admission flag. Size,
/// timestamps, language, parse state and skip reason are metadata and are never
/// identity inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotFileIdentity {
    /// Workspace-relative path.
    pub path: String,
    /// BLAKE3 hash of the exact content analyzed.
    pub content_hash: [u8; 32],
    /// Classification discriminant of the file.
    pub classification: u8,
    /// Whether the file was admitted (not excluded by policy).
    pub admitted: bool,
}

impl SnapshotFileIdentity {
    /// Build one canonical file identity from its four identity fields.
    pub fn new(
        path: impl Into<String>,
        content_hash: [u8; 32],
        classification: u8,
        admitted: bool,
    ) -> Self {
        Self {
            path: path.into(),
            content_hash,
            classification,
            admitted,
        }
    }
}

/// Canonical identity inputs of a source snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotIdentity<'a> {
    /// Normalized canonical workspace root identity.
    pub workspace: &'a str,
    /// Every file entry of the inventory; ordered by path before hashing.
    pub files: &'a [SnapshotFileIdentity],
    /// Hash of the effective configuration.
    pub config_hash: [u8; 32],
    /// Analyzer (indexer) version that produced the inventory.
    pub analyzer_version: &'a str,
    /// `(adapter id, version)` pairs; ordered by adapter id before hashing.
    pub adapters: &'a [(String, String)],
    /// Schema version of the snapshot the identity is derived for.
    pub schema_version: u32,
}

/// Deterministic identity of a source snapshot over its whole manifest.
///
/// Inputs are the workspace, every file entry as (path, content hash,
/// classification discriminant, admitted flag), the effective configuration hash,
/// the analyzer version, the adapter versions and the snapshot schema version.
/// File entries are ordered by path and adapter versions by adapter id, so the
/// digest does not depend on discovery or configuration order.
pub fn snapshot_id(input: &SnapshotIdentity<'_>) -> Digest {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&IDENTITY_SCHEME_VERSION.to_le_bytes());
    hasher.update(input.workspace.as_bytes());
    hasher.update(&input.config_hash);
    hasher.update(input.analyzer_version.as_bytes());
    hasher.update(&input.schema_version.to_le_bytes());

    // Sort file entries by path for canonical ordering
    let mut sorted_files = input.files.to_vec();
    sorted_files.sort_by(|left, right| left.path.cmp(&right.path));
    for file in sorted_files {
        hasher.update(file.path.as_bytes());
        hasher.update(&file.content_hash);
        hasher.update(&[file.classification]);
        hasher.update(&[file.admitted as u8]);
    }

    // Sort adapter versions by adapter_id for canonical ordering
    let mut sorted_adapters = input.adapters.to_vec();
    sorted_adapters.sort_by(|left, right| left.0.cmp(&right.0));
    for (adapter_id, version) in sorted_adapters {
        hasher.update(adapter_id.as_bytes());
        hasher.update(version.as_bytes());
    }

    Digest(*hasher.finalize().as_bytes())
}

// ---------------------------------------------------------------------------
// Warning identity
// ---------------------------------------------------------------------------

/// Canonical identity inputs of an analysis warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WarningIdentity<'a> {
    /// Warning code token of the producing model.
    pub code: &'a str,
    /// Workspace-relative path, when the warning is file-scoped.
    pub file_path: Option<&'a str>,
    /// Source location as `(line, column)`, when known.
    pub location: Option<(u32, u32)>,
    /// Human-readable subject.
    pub subject: &'a str,
    /// Human-readable message.
    pub message: &'a str,
}

/// Deterministic warning identity derived from the warning's own content.
///
/// Inputs are the warning code token, the workspace-relative file path, the
/// source location, the subject and the message, encoded under
/// [`IDENTITY_SCHEME_VERSION`]. Wall-clock time, memory addresses, traversal
/// order and process state are never inputs, so exporting the same diagnostics
/// twice yields the same identities. Each part is length-prefixed, so a path or
/// message that contains the separator cannot collide with another warning.
pub fn warning_id(input: &WarningIdentity<'_>) -> String {
    let location = input
        .location
        .map(|(line, column)| format!("{}:{}", line, column))
        .unwrap_or_default();
    let mut canonical = format!("v{}", IDENTITY_SCHEME_VERSION);
    for part in [
        input.code,
        input.file_path.unwrap_or_default(),
        &location,
        input.subject,
        input.message,
    ] {
        canonical.push('|');
        canonical.push_str(&part.len().to_string());
        canonical.push(':');
        canonical.push_str(part);
    }
    canonical
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The canonical node inputs the pre-relocation implementation hashed.
    fn node<'a>(kind: &'a str, name: &'a str, qualified_name: Option<&'a str>) -> NodeIdentity<'a> {
        NodeIdentity {
            kind,
            name,
            qualified_name,
            workspace: "/workspace",
            project: None,
            package: None,
        }
    }

    /// The identity values below were captured from the implementation that ran
    /// **before** the derivation moved into this crate (slice 1.2b-1a), with
    /// exactly these inputs. They must never change: a mismatch here means every
    /// stored node identity in every workspace changed silently.
    #[test]
    fn test_node_id_is_the_captured_digest() {
        assert_eq!(
            node_id(&node("module", "src/lib.rs", Some("crate::lib"))).to_hex(),
            "ed3669af88cc74105496d85568206fa2fe90700f040101b53a9614c3e98c9bc8"
        );
    }

    /// The canonical node string is version, kind, workspace and name joined with
    /// `|`, extended by the optional qualified name, project and package.
    #[test]
    fn test_node_canonical_identity_is_the_pinned_encoding() {
        assert_eq!(
            node_canonical_identity(&node("module", "src/lib.rs", Some("crate::lib"))),
            "v1|module|/workspace|src/lib.rs|crate::lib"
        );
        assert_eq!(
            node_canonical_identity(&NodeIdentity {
                kind: "file",
                name: "Cargo.toml",
                qualified_name: None,
                workspace: "/workspace",
                project: Some("/workspace\0Cargo.toml"),
                package: Some("/workspace\0Cargo.toml#warned\0"),
            }),
            "v1|file|/workspace|Cargo.toml|/workspace\0Cargo.toml|/workspace\0Cargo.toml#warned\0"
        );
    }

    /// Every node identity input participates in the digest.
    #[test]
    fn test_node_identity_covers_every_input() {
        let base = node("module", "src/lib.rs", Some("crate::lib"));

        assert_ne!(
            node_id(&base),
            node_id(&node("file", "src/lib.rs", Some("crate::lib")))
        );
        assert_ne!(
            node_id(&base),
            node_id(&node("module", "src/other.rs", Some("crate::lib")))
        );
        assert_ne!(node_id(&base), node_id(&node("module", "src/lib.rs", None)));
        assert_ne!(
            node_id(&base),
            node_id(&NodeIdentity {
                project: Some("/workspace\0Cargo.toml"),
                ..base.clone()
            })
        );
        assert_ne!(
            node_id(&base),
            node_id(&NodeIdentity {
                package: Some("/workspace\0Cargo.toml#warned\0"),
                ..base.clone()
            })
        );
    }

    /// The edge digest captured from the pre-relocation implementation.
    #[test]
    fn test_edge_id_is_the_captured_digest() {
        assert_eq!(
            edge_id(&EdgeIdentity {
                source: node_id(&node("module", "src/lib.rs", Some("crate::lib"))).into(),
                target: node_id(&node("module", "src/other.rs", Some("crate::other"))).into(),
                kind: "dependson",
            })
            .to_hex(),
            "5323b3261cee83804ff6e925c0127716addd9d480288f1ea286bc9d2bdadb484"
        );
    }

    /// The kind token is the lowercase `Debug` form, not the serde snake_case
    /// form: passing `depends_on` would change every edge identity, so the two
    /// must stay distinguishable here.
    #[test]
    fn test_edge_identity_is_sensitive_to_the_kind_token() {
        let source: [u8; 32] = node_id(&node("module", "src/lib.rs", None)).into();
        let target: [u8; 32] = node_id(&node("module", "src/other.rs", None)).into();

        let debug_form = edge_id(&EdgeIdentity {
            source,
            target,
            kind: "dependson",
        });
        let serde_form = edge_id(&EdgeIdentity {
            source,
            target,
            kind: "depends_on",
        });

        assert_ne!(debug_form, serde_form);
        assert_ne!(
            debug_form,
            edge_id(&EdgeIdentity {
                source,
                target,
                kind: "imports",
            })
        );
    }

    /// The canonical snapshot inventory the pre-relocation implementation hashed:
    /// two files, a `[7; 32]` configuration hash, analyzer `0.1.0`, the `cargo`
    /// and `npm` adapters at `0.1.0` and schema version 1.
    fn canonical_files() -> [SnapshotFileIdentity; 2] {
        [
            SnapshotFileIdentity::new("Cargo.toml", [3; 32], 2, true),
            SnapshotFileIdentity::new("src/a.rs", [1; 32], 1, true),
        ]
    }

    fn canonical_adapters() -> [(String, String); 2] {
        [
            ("cargo".to_string(), "0.1.0".to_string()),
            ("npm".to_string(), "0.1.0".to_string()),
        ]
    }

    fn derive_snapshot(
        workspace: &str,
        files: &[SnapshotFileIdentity],
        config_hash: [u8; 32],
        analyzer_version: &str,
        adapters: &[(String, String)],
        schema_version: u32,
    ) -> Digest {
        snapshot_id(&SnapshotIdentity {
            workspace,
            files,
            config_hash,
            analyzer_version,
            adapters,
            schema_version,
        })
    }

    fn canonical_snapshot(workspace: &str) -> Digest {
        derive_snapshot(
            workspace,
            &canonical_files(),
            [7; 32],
            "0.1.0",
            &canonical_adapters(),
            1,
        )
    }

    /// The snapshot digest captured from the pre-relocation implementation.
    #[test]
    fn test_snapshot_id_is_the_captured_digest() {
        assert_eq!(
            canonical_snapshot("/workspace").to_hex(),
            "818ba03b0294128f750f2bc6e726fc3f5293563bf78831f1c538665f6844ed6b"
        );
    }

    /// File entries and adapter versions are sorted before hashing, so discovery
    /// and configuration order never reach the digest.
    #[test]
    fn test_snapshot_identity_is_order_independent() {
        let reversed_files = [
            SnapshotFileIdentity::new("src/a.rs", [1; 32], 1, true),
            SnapshotFileIdentity::new("Cargo.toml", [3; 32], 2, true),
        ];
        let reversed_adapters = [
            ("npm".to_string(), "0.1.0".to_string()),
            ("cargo".to_string(), "0.1.0".to_string()),
        ];

        assert_eq!(
            canonical_snapshot("/workspace"),
            derive_snapshot(
                "/workspace",
                &reversed_files,
                [7; 32],
                "0.1.0",
                &reversed_adapters,
                1
            )
        );
    }

    /// Every snapshot identity input participates in the digest.
    #[test]
    fn test_snapshot_identity_covers_every_input() {
        let base = canonical_snapshot("/workspace");
        let admitted_changed = [
            SnapshotFileIdentity::new("Cargo.toml", [3; 32], 2, false),
            SnapshotFileIdentity::new("src/a.rs", [1; 32], 1, true),
        ];
        let hash_changed = [
            SnapshotFileIdentity::new("Cargo.toml", [4; 32], 2, true),
            SnapshotFileIdentity::new("src/a.rs", [1; 32], 1, true),
        ];
        let classification_changed = [
            SnapshotFileIdentity::new("Cargo.toml", [3; 32], 1, true),
            SnapshotFileIdentity::new("src/a.rs", [1; 32], 1, true),
        ];
        let adapter_changed = [("cargo".to_string(), "0.2.0".to_string())];

        assert_ne!(base, canonical_snapshot("/other"));
        assert_ne!(
            base,
            derive_snapshot(
                "/workspace",
                &admitted_changed,
                [7; 32],
                "0.1.0",
                &canonical_adapters(),
                1
            )
        );
        assert_ne!(
            base,
            derive_snapshot(
                "/workspace",
                &hash_changed,
                [7; 32],
                "0.1.0",
                &canonical_adapters(),
                1
            )
        );
        assert_ne!(
            base,
            derive_snapshot(
                "/workspace",
                &classification_changed,
                [7; 32],
                "0.1.0",
                &canonical_adapters(),
                1
            )
        );
        assert_ne!(
            base,
            derive_snapshot(
                "/workspace",
                &canonical_files(),
                [8; 32],
                "0.1.0",
                &canonical_adapters(),
                1
            )
        );
        assert_ne!(
            base,
            derive_snapshot(
                "/workspace",
                &canonical_files(),
                [7; 32],
                "0.2.0",
                &canonical_adapters(),
                1
            )
        );
        assert_ne!(
            base,
            derive_snapshot(
                "/workspace",
                &canonical_files(),
                [7; 32],
                "0.1.0",
                &adapter_changed,
                1
            )
        );
        assert_ne!(
            base,
            derive_snapshot(
                "/workspace",
                &canonical_files(),
                [7; 32],
                "0.1.0",
                &canonical_adapters(),
                2
            )
        );
    }

    /// Warning identity is a function of the warning's content, so two runs that
    /// produce the same diagnostic produce the same id.
    #[test]
    fn test_warning_identity_is_deterministic_from_content() {
        let warning = || WarningIdentity {
            code: "file_too_large",
            file_path: None,
            location: None,
            subject: "File exceeds the size limit",
            message: "file size 20 exceeds the limit of 10 bytes",
        };

        let first = warning_id(&warning());
        assert_eq!(first, warning_id(&warning()));

        // Unrelated warnings derived in between must not influence the result
        // either: no counter, clock or other process state leaks into the identity.
        for index in 0..64 {
            let _ = warning_id(&WarningIdentity {
                code: "file_too_large",
                file_path: None,
                location: None,
                subject: "noise",
                message: &format!("unrelated message {}", index),
            });
        }
        assert_eq!(first, warning_id(&warning()));
    }

    /// The identity is the version marker plus five length-prefixed parts and
    /// nothing else. This pins the encoding, so a clock, counter or other
    /// incidental input creeping back into warning identity fails here instead of
    /// silently breaking determinism. Update the expected literal only together
    /// with [`IDENTITY_SCHEME_VERSION`].
    #[test]
    fn test_warning_identity_is_the_canonical_content_encoding() {
        assert_eq!(
            warning_id(&WarningIdentity {
                code: "file_too_large",
                file_path: Some("src/main.rs"),
                location: Some((5, 0)),
                subject: "File exceeds the size limit",
                message: "file size 20 exceeds the limit of 10 bytes",
            }),
            "v1|14:file_too_large|11:src/main.rs|3:5:0|27:File exceeds the size limit|42:file size 20 exceeds the limit of 10 bytes"
        );
    }

    /// Every identity input participates: code, path, location, subject, message.
    #[test]
    fn test_warning_identity_covers_code_path_location_and_message() {
        let base = WarningIdentity {
            code: "file_too_large",
            file_path: None,
            location: None,
            subject: "subject",
            message: "message",
        };
        let base = warning_id(&base);

        assert_ne!(
            base,
            warning_id(&WarningIdentity {
                code: "file_unreadable",
                ..base_input()
            })
        );
        assert_ne!(
            base,
            warning_id(&WarningIdentity {
                file_path: Some("src/main.rs"),
                ..base_input()
            })
        );
        assert_ne!(
            warning_id(&WarningIdentity {
                file_path: Some("src/main.rs"),
                ..base_input()
            }),
            warning_id(&WarningIdentity {
                file_path: Some("src/main.rs"),
                location: Some((5, 0)),
                ..base_input()
            })
        );
        assert_ne!(
            warning_id(&WarningIdentity {
                file_path: Some("src/main.rs"),
                location: Some((5, 0)),
                ..base_input()
            }),
            warning_id(&WarningIdentity {
                file_path: Some("src/main.rs"),
                location: Some((4, 0)),
                ..base_input()
            })
        );
        assert_ne!(
            base,
            warning_id(&WarningIdentity {
                subject: "another subject",
                ..base_input()
            })
        );
        assert_ne!(
            base,
            warning_id(&WarningIdentity {
                message: "another message",
                ..base_input()
            })
        );
    }

    fn base_input() -> WarningIdentity<'static> {
        WarningIdentity {
            code: "file_too_large",
            file_path: None,
            location: None,
            subject: "subject",
            message: "message",
        }
    }

    /// Identity encodes the scheme version, so a construction change can revoke
    /// previously exported identities.
    #[test]
    fn test_warning_identity_is_versioned() {
        assert!(
            warning_id(&base_input()).starts_with(&format!("v{}", IDENTITY_SCHEME_VERSION)),
            "unexpected identity: {}",
            warning_id(&base_input())
        );
    }

    /// A digest survives a hexadecimal round trip in both letter cases.
    #[test]
    fn test_digest_hex_round_trip() {
        let digest = Digest::from_bytes([0xab; 32]);
        let hex = digest.to_hex();

        assert_eq!(hex, "ab".repeat(32));
        assert_eq!(hex.parse::<Digest>().unwrap(), digest);
        assert_eq!(hex.to_uppercase().parse::<Digest>().unwrap(), digest);
        assert_eq!(digest.to_string(), hex);
        assert_eq!(digest.short_hex().len(), 16);
    }

    /// Wrong lengths and non-hexadecimal characters are rejected, never truncated
    /// and never zero-filled.
    #[test]
    fn test_digest_hex_rejects_invalid_input() {
        assert_eq!(
            "ab".repeat(31).parse::<Digest>(),
            Err(DigestHexError::InvalidLength { bytes: 31 })
        );
        assert_eq!(
            "ab".repeat(33).parse::<Digest>(),
            Err(DigestHexError::InvalidLength { bytes: 33 })
        );
        assert!(matches!(
            "zz".repeat(32).parse::<Digest>(),
            Err(DigestHexError::InvalidHex(_))
        ));
    }
}
