//! Relation kinds and their identity (RFC-002 §8.3).
//!
//! The seven deferred kinds are data here and not descriptor rows: §8.3's registry
//! needs an owner document, a version added and its consumers, and no step in this
//! tree can supply those yet.

use crate::canonical::{CanonicalEncode, CanonicalEncoder};
use crate::identity::{Digest, EdgeIdentity, edge_id};
use std::borrow::Cow;
use std::fmt;

/// The six core relation kinds of §8.3, closed.
///
/// The tokens are frozen: [`crate::identity::edge_id`] hashed them for every stored
/// edge, so `dependson` is the token and not the serde snake_case `depends_on`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RelationKind {
    Contains,
    Declares,
    Implements,
    Imports,
    Calls,
    Creates,
}

impl RelationKind {
    /// The canonical token of this kind, pinned by a test.
    ///
    /// The six reproduce the domain's frozen `EdgeKind::canonical_token` spelling,
    /// because that spelling is what every stored edge digest already hashed.
    #[must_use]
    pub const fn canonical_token(self) -> &'static str {
        match self {
            Self::Contains => "contains",
            Self::Declares => "declares",
            Self::Implements => "implements",
            Self::Imports => "imports",
            Self::Calls => "calls",
            Self::Creates => "creates",
        }
    }
}

impl CanonicalEncode for RelationKind {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_str(self.canonical_token());
    }
}

/// An extended-tier kind of §8.3: a mandatory `namespace:kind` key, not a closed set.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExtendedKind {
    namespace: String,
    kind: String,
}

impl ExtendedKind {
    /// Build an extended kind, rejecting an empty namespace or kind and any `:`
    /// inside either, so the canonical key is unambiguous.
    pub fn new(
        namespace: impl Into<String>,
        kind: impl Into<String>,
    ) -> Result<Self, ExtendedKindError> {
        let namespace = namespace.into();
        let kind = kind.into();
        if namespace.is_empty() {
            return Err(ExtendedKindError::EmptyNamespace);
        }
        if kind.is_empty() {
            return Err(ExtendedKindError::EmptyKind);
        }
        if namespace.contains(':') {
            return Err(ExtendedKindError::NamespaceContainsSeparator);
        }
        if kind.contains(':') {
            return Err(ExtendedKindError::KindContainsSeparator);
        }
        Ok(Self { namespace, kind })
    }

    /// The namespace, the owner of the kind.
    #[must_use]
    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    /// The kind name inside the namespace.
    #[must_use]
    pub fn kind(&self) -> &str {
        &self.kind
    }

    /// The canonical key, `namespace:kind`.
    #[must_use]
    pub fn canonical_key(&self) -> String {
        format!("{}:{}", self.namespace, self.kind)
    }
}

/// Rejected extended-kind construction.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExtendedKindError {
    /// The namespace is empty.
    #[error("an extended kind requires a non-empty namespace")]
    EmptyNamespace,
    /// The kind name is empty.
    #[error("an extended kind requires a non-empty kind name")]
    EmptyKind,
    /// The namespace contains the key separator.
    #[error("an extended kind namespace cannot contain ':'")]
    NamespaceContainsSeparator,
    /// The kind name contains the key separator.
    #[error("an extended kind kind name cannot contain ':'")]
    KindContainsSeparator,
}

/// A relation kind of either tier; §8.3 lets nothing belong to both.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RelationKindRef {
    /// A core kind.
    Core(RelationKind),
    /// An extended, namespaced kind.
    Extended(ExtendedKind),
}

impl RelationKindRef {
    /// The token `relation_id` hashes: the frozen core token, or `namespace:kind`.
    #[must_use]
    pub fn canonical_key(&self) -> Cow<'_, str> {
        match self {
            Self::Core(kind) => Cow::Borrowed(kind.canonical_token()),
            Self::Extended(kind) => Cow::Owned(kind.canonical_key()),
        }
    }
}

impl From<RelationKind> for RelationKindRef {
    fn from(kind: RelationKind) -> Self {
        Self::Core(kind)
    }
}

impl From<ExtendedKind> for RelationKindRef {
    fn from(kind: ExtendedKind) -> Self {
        Self::Extended(kind)
    }
}

/// One relation kind RFC-003 §8.2 deferred out of the core (§8.3 review outcome).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeferredRelationKind {
    /// Namespace of the extended-tier key: the document that deferred the kind.
    pub namespace: &'static str,
    /// Kind name of the extended-tier key, in RFC-002's snake_case spelling.
    pub kind: &'static str,
    /// The document that deferred it, with the decision that ordered it.
    pub deferred_by: &'static str,
}

impl DeferredRelationKind {
    /// The extended-tier key of this kind, `namespace:kind`.
    #[must_use]
    pub fn canonical_key(&self) -> String {
        format!("{}:{}", self.namespace, self.kind)
    }
}

/// The seven kinds that left the core for the extended tier (§8.3, RFC-003 §8.2,
/// `DR-LF-01` option (b)), in the order the amendment lists them.
///
/// The namespace names the document that deferred them, because no producer exists yet
/// to give them one: a frontend or the manifest side that later attributes one
/// registers its own row.
pub const DEFERRED_RELATION_KINDS: &[DeferredRelationKind] = &[
    DeferredRelationKind {
        namespace: "rfc003",
        kind: "references",
        deferred_by: "RFC-003 §8.2 / DR-LF-01",
    },
    DeferredRelationKind {
        namespace: "rfc003",
        kind: "composes",
        deferred_by: "RFC-003 §8.2 / DR-LF-01",
    },
    DeferredRelationKind {
        namespace: "rfc003",
        kind: "extends",
        deferred_by: "RFC-003 §8.2 / DR-LF-01",
    },
    DeferredRelationKind {
        namespace: "rfc003",
        kind: "depends_on",
        deferred_by: "RFC-003 §8.2 / DR-LF-01",
    },
    DeferredRelationKind {
        namespace: "rfc003",
        kind: "delegates_to",
        deferred_by: "RFC-003 §8.2 / DR-LF-01",
    },
    DeferredRelationKind {
        namespace: "rfc003",
        kind: "emits",
        deferred_by: "RFC-003 §8.2 / DR-LF-01",
    },
    DeferredRelationKind {
        namespace: "rfc003",
        kind: "subscribes_to",
        deferred_by: "RFC-003 §8.2 / DR-LF-01",
    },
];

/// The identity of one relation, as raw bytes (§8.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RelationId(Digest);

impl RelationId {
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

impl From<Digest> for RelationId {
    fn from(digest: Digest) -> Self {
        Self(digest)
    }
}

impl From<RelationId> for Digest {
    fn from(id: RelationId) -> Self {
        id.0
    }
}

impl fmt::Display for RelationId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.to_hex())
    }
}

impl CanonicalEncode for RelationId {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_digest(&self.0);
    }
}

/// Canonical identity inputs of one relation (§8.7).
///
/// Resolution and attributes are deliberately absent: two relations differing only in
/// how they were resolved share an id (§8.3 invariant 1, FR-IR-016).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationIdentity {
    /// Raw digest of the source fact.
    pub source: Digest,
    /// Raw digest of the target fact.
    pub target: Digest,
    /// The kind of relation, core or extended.
    pub kind: RelationKindRef,
}

/// The identity of a relation, derived from its canonical inputs (§8.7).
///
/// Delegates to [`crate::identity::edge_id`] with the frozen token, so a relation fact
/// and the domain edge for the same triple are the same 32 bytes.
#[must_use]
pub fn relation_id(input: &RelationIdentity) -> Digest {
    edge_id(&EdgeIdentity {
        source: input.source.into(),
        target: input.target.into(),
        kind: &input.kind.canonical_key(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::{EntityIdentity, EntityKind, entity_id};

    fn file(coordinate: &str) -> Digest {
        entity_id(&EntityIdentity {
            workspace: "workspace:///",
            kind: EntityKind::File,
            coordinate,
        })
    }

    fn core(kind: RelationKind) -> RelationKindRef {
        RelationKindRef::Core(kind)
    }

    /// Every core token is the exact frozen spelling.
    #[test]
    fn test_relation_kind_canonical_tokens() {
        let expected = [
            (RelationKind::Contains, "contains"),
            (RelationKind::Declares, "declares"),
            (RelationKind::Implements, "implements"),
            (RelationKind::Imports, "imports"),
            (RelationKind::Calls, "calls"),
            (RelationKind::Creates, "creates"),
        ];

        for (kind, token) in expected {
            assert_eq!(kind.canonical_token(), token);
        }
    }

    /// §8.3's review outcome: six core kinds and seven deferred extended keys, which
    /// is the whole thirteen.
    #[test]
    fn test_core_kinds_and_deferred_keys_match_the_amendment() {
        let core_tokens = [
            RelationKind::Contains,
            RelationKind::Declares,
            RelationKind::Implements,
            RelationKind::Imports,
            RelationKind::Calls,
            RelationKind::Creates,
        ]
        .map(RelationKind::canonical_token);

        assert_eq!(
            core_tokens,
            [
                "contains",
                "declares",
                "implements",
                "imports",
                "calls",
                "creates"
            ]
        );

        let deferred_keys: Vec<String> = DEFERRED_RELATION_KINDS
            .iter()
            .map(DeferredRelationKind::canonical_key)
            .collect();

        assert_eq!(
            deferred_keys,
            [
                "rfc003:references",
                "rfc003:composes",
                "rfc003:extends",
                "rfc003:depends_on",
                "rfc003:delegates_to",
                "rfc003:emits",
                "rfc003:subscribes_to",
            ]
        );
        assert_eq!(core_tokens.len() + deferred_keys.len(), 13);

        for deferred in DEFERRED_RELATION_KINDS {
            assert!(deferred.deferred_by.contains("RFC-003 §8.2"));
            let kind = ExtendedKind::new(deferred.namespace, deferred.kind)
                .expect("a deferred key is a valid extended kind");
            assert_eq!(kind.canonical_key(), deferred.canonical_key());
        }
    }

    /// An extended kind needs both parts and neither may contain the key separator.
    #[test]
    fn test_extended_kind_requires_namespace_and_kind() {
        assert_eq!(
            ExtendedKind::new("", "trait_method"),
            Err(ExtendedKindError::EmptyNamespace)
        );
        assert_eq!(
            ExtendedKind::new("rust", ""),
            Err(ExtendedKindError::EmptyKind)
        );
        assert_eq!(
            ExtendedKind::new("ru:st", "trait_method"),
            Err(ExtendedKindError::NamespaceContainsSeparator)
        );
        assert_eq!(
            ExtendedKind::new("rust", "trait:method"),
            Err(ExtendedKindError::KindContainsSeparator)
        );

        let kind = ExtendedKind::new("rust", "trait_method").expect("valid extended kind");
        assert_eq!(kind.namespace(), "rust");
        assert_eq!(kind.kind(), "trait_method");
        assert_eq!(kind.canonical_key(), "rust:trait_method");
    }

    /// The relation id is the frozen edge digest for the same triple: two ids for one
    /// relation would make the IR and the domain disagree.
    #[test]
    fn test_relation_id_is_the_frozen_edge_digest() {
        let input = RelationIdentity {
            source: file("crates/a/src/lib.rs"),
            target: file("crates/b/src/lib.rs"),
            kind: core(RelationKind::Imports),
        };

        assert_eq!(
            relation_id(&input),
            edge_id(&EdgeIdentity {
                source: input.source.into(),
                target: input.target.into(),
                kind: "imports",
            })
        );
    }

    /// The digests captured before the core shrank from thirteen kinds to six, so no
    /// core kind's identity moved when the enum did.
    #[test]
    fn test_relation_id_golden_core_kinds() {
        let source = Digest::from_bytes([0x11; 32]);
        let target = Digest::from_bytes([0x22; 32]);
        let expected = [
            (
                RelationKind::Contains,
                "435d9d338f4d389f6e165fc24d12b2508698b20d91f9d87b1d115fe32a42f634",
            ),
            (
                RelationKind::Declares,
                "188608520cd81f8f240722a33921d24a6c39829c20957d59eb9066a81c3e3ec6",
            ),
            (
                RelationKind::Implements,
                "5c0c5b1b30b5bb42a44fa7c4dfc850b5c478821db669e2b91d4383ee0a638eed",
            ),
            (
                RelationKind::Imports,
                "626b456ee9b5b865b879e7df7e3de298a6fa4e509294ca4676842ecc41a26155",
            ),
            (
                RelationKind::Calls,
                "151358ad7db45afed58dd413fcb7263715f530364d788c7f411f9e4a58b0a6da",
            ),
            (
                RelationKind::Creates,
                "0273ac088458c24c3679cfa27ef726fd7cc645cb380a44436e1a4efd384acdcd",
            ),
        ];

        for (kind, hex) in expected {
            let id = relation_id(&RelationIdentity {
                source,
                target,
                kind: core(kind),
            });
            assert_eq!(id.to_hex(), hex, "{kind:?}");
        }
    }

    /// Every identity input participates in the digest, in both tiers.
    #[test]
    fn test_relation_id_covers_every_input() {
        let base = RelationIdentity {
            source: file("crates/a/src/lib.rs"),
            target: file("crates/b/src/lib.rs"),
            kind: core(RelationKind::Imports),
        };

        assert_ne!(
            relation_id(&base),
            relation_id(&RelationIdentity {
                source: base.source,
                target: base.source,
                kind: base.kind.clone(),
            })
        );
        assert_ne!(
            relation_id(&base),
            relation_id(&RelationIdentity {
                kind: core(RelationKind::Declares),
                ..base.clone()
            })
        );

        let extended = RelationIdentity {
            kind: RelationKindRef::Extended(
                ExtendedKind::new("rust", "trait_method").expect("valid extended kind"),
            ),
            ..base.clone()
        };
        assert_ne!(relation_id(&base), relation_id(&extended));
        assert_ne!(
            relation_id(&extended),
            relation_id(&RelationIdentity {
                kind: RelationKindRef::Extended(
                    ExtendedKind::new("ts", "trait_method").expect("valid extended kind"),
                ),
                ..base.clone()
            })
        );
        assert_ne!(
            relation_id(&extended),
            relation_id(&RelationIdentity {
                kind: RelationKindRef::Extended(
                    ExtendedKind::new("rust", "trait_field").expect("valid extended kind"),
                ),
                ..base
            })
        );
    }

    /// The same triple always derives the same bytes, in both tiers.
    #[test]
    fn test_relation_id_is_stable_across_derivations() {
        let input = RelationIdentity {
            source: file("crates/a/src/lib.rs"),
            target: file("crates/b/src/lib.rs"),
            kind: core(RelationKind::Declares),
        };
        let extended = RelationIdentity {
            kind: RelationKindRef::Extended(
                ExtendedKind::new("rust", "trait_method").expect("valid extended kind"),
            ),
            ..input.clone()
        };

        assert_eq!(relation_id(&input), relation_id(&input));
        assert_eq!(relation_id(&extended), relation_id(&extended));
    }
}
