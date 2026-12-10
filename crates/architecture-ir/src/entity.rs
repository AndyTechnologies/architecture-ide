//! Entities and their kind vocabulary (RFC-002 §8.2).

use crate::canonical::{CanonicalEncode, CanonicalEncoder};
use crate::identity::{Digest, IDENTITY_SCHEME_VERSION};
use std::fmt;

/// The entity kinds of §8.2.
///
/// An external dependency is an entity, not a relation (§8.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntityKind {
    /// The workspace root.
    Workspace,
    /// A project inside the workspace.
    Project,
    /// A package inside a project.
    Package,
    /// A directory.
    Directory,
    /// A source or configuration file.
    File,
    /// A module declared inside a file.
    Module,
    /// A dependency that exists outside the workspace.
    ExternalDependency,
}

impl EntityKind {
    /// The canonical token of this kind, pinned by a test.
    #[must_use]
    pub const fn canonical_token(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::Project => "project",
            Self::Package => "package",
            Self::Directory => "directory",
            Self::File => "file",
            Self::Module => "module",
            Self::ExternalDependency => "externaldependency",
        }
    }
}

impl CanonicalEncode for EntityKind {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_str(self.canonical_token());
    }
}

/// The identity of one entity, as raw bytes (§8.7), ordered by those bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityId(Digest);

impl EntityId {
    /// Wrap raw digest bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(Digest::from_bytes(bytes))
    }

    /// Borrow the raw digest bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        self.0.as_bytes()
    }

    /// The digest this id wraps.
    #[must_use]
    pub const fn digest(&self) -> Digest {
        self.0
    }

    /// Lowercase hexadecimal representation, for diagnostics and fixtures.
    #[must_use]
    pub fn to_hex(&self) -> String {
        self.0.to_hex()
    }
}

impl From<Digest> for EntityId {
    fn from(digest: Digest) -> Self {
        Self(digest)
    }
}

impl From<EntityId> for Digest {
    fn from(id: EntityId) -> Self {
        id.0
    }
}

impl fmt::Display for EntityId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.to_hex())
    }
}

impl CanonicalEncode for EntityId {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_digest(&self.0);
    }
}

/// Canonical identity inputs of one entity (§8.7), in the spec's order.
///
/// The coordinate is a workspace-relative path or a package coordinate, never an
/// absolute path, a line number or a traversal position (§8.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityIdentity<'a> {
    /// Normalized canonical workspace identity.
    pub workspace: &'a str,
    /// The kind of entity.
    pub kind: EntityKind,
    /// Canonical relative path or package coordinate.
    pub coordinate: &'a str,
}

impl CanonicalEncode for EntityIdentity<'_> {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_u8(IDENTITY_SCHEME_VERSION);
        encoder.push_str(self.workspace);
        self.kind.encode_canonical(encoder);
        encoder.push_str(self.coordinate);
    }
}

/// The identity of an entity, derived from its canonical inputs (§8.7).
///
/// It survives content edits: the coordinate names the thing, not its bytes.
#[must_use]
pub fn entity_id(input: &EntityIdentity<'_>) -> Digest {
    input.canonical_hash()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity<'a>(workspace: &'a str, kind: EntityKind, coordinate: &'a str) -> EntityIdentity<'a> {
        EntityIdentity {
            workspace,
            kind,
            coordinate,
        }
    }

    /// Every token is the exact lowercase spelling the schema fixes.
    #[test]
    fn test_entity_kind_canonical_tokens() {
        let expected = [
            (EntityKind::Workspace, "workspace"),
            (EntityKind::Project, "project"),
            (EntityKind::Package, "package"),
            (EntityKind::Directory, "directory"),
            (EntityKind::File, "file"),
            (EntityKind::Module, "module"),
            (EntityKind::ExternalDependency, "externaldependency"),
        ];

        for (kind, token) in expected {
            assert_eq!(kind.canonical_token(), token);
        }
    }

    /// The same inputs always produce the same id.
    #[test]
    fn test_entity_id_is_stable() {
        let input = entity("workspace:///", EntityKind::File, "src/lib.rs");

        assert_eq!(entity_id(&input), entity_id(&input));
    }

    /// Every identity input participates in the digest.
    #[test]
    fn test_entity_id_covers_every_input() {
        let base = entity("workspace:///", EntityKind::File, "src/lib.rs");

        assert_ne!(
            entity_id(&base),
            entity_id(&entity("workspace://other", EntityKind::File, "src/lib.rs"))
        );
        assert_ne!(
            entity_id(&base),
            entity_id(&entity("workspace:///", EntityKind::Module, "src/lib.rs"))
        );
        assert_ne!(
            entity_id(&base),
            entity_id(&entity("workspace:///", EntityKind::File, "src/other.rs"))
        );
    }

    /// The parts are length-prefixed, so a field boundary cannot be crossed.
    #[test]
    fn test_entity_id_cannot_collide_across_field_boundaries() {
        assert_ne!(
            entity_id(&entity("a", EntityKind::File, "bc")),
            entity_id(&entity("ab", EntityKind::File, "c"))
        );
    }
}
