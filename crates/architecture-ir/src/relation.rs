//! Relation kinds and their identity (RFC-002 §8.3).
//!
//! Tier 1 of §8.3 is **closed at thirteen kinds**, and the six that already exist keep
//! their spelling verbatim, which is why `DependsOn` is `"dependson"` here and not the
//! serde snake_case `"depends_on"` — [`crate::identity::edge_id`] hashed that spelling
//! for every stored edge, so passing the serialized form would change every edge
//! identity in the workspace.
//!
//! Only `Imports`, `Declares` and `References` have a producer in this tree: they are
//! what a syntax frontend can assert without resolving anything (§8.10). The other ten
//! are the vocabulary the schema closes, not dead code to be discovered later — a core
//! kind is a [`crate::fact::IR_SCHEMA_VERSION`] event, so the table is written once
//! here and pinned by a test.
//!
//! # `RelationId` is frozen to the existing edge digest
//!
//! §8.7 gives `RelationId` exactly the inputs [`crate::identity::edge_id`] already
//! consumes, in the same order. Deriving them differently would mint two ids for one
//! relation — the IR's and the domain's — and the assembler (IR-9) would have no way to
//! tell which one a consumer holds. [`relation_id`] therefore delegates, and a test
//! pins the equality, so no drift can be introduced later without failing here.

use crate::canonical::{CanonicalEncode, CanonicalEncoder};
use crate::identity::{Digest, EdgeIdentity, edge_id};
use std::fmt;

/// The thirteen core relation kinds of §8.3, closed.
///
/// The first three are the MVP set the domain marks as such; `Declares` and
/// `References` are the two new kinds this feature's parser emits beside `Imports`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RelationKind {
    /// Container → contained (§8.3 #1).
    Contains,
    /// Importer → imported (§8.3 #2).
    Imports,
    /// Consumer → provider (§8.3 #3).
    DependsOn,
    /// Declaring scope → declared thing (§8.3 #4).
    Declares,
    /// Whole → part, where the part outlives the whole (§8.3 #5).
    Composes,
    /// Referencing site → referenced thing, weaker than `Imports` (§8.3 #6).
    References,
    /// Caller → callee (§8.3 #7).
    Calls,
    /// Implementing → implemented (§8.3 #8).
    Implements,
    /// Derived → base (§8.3 #9).
    Extends,
    /// Creator → created entity or symbol (§8.3 #10).
    Creates,
    /// Delegator → delegate, forwarding work (§8.3 #11).
    DelegatesTo,
    /// Emitter → emitted event or channel (§8.3 #12).
    Emits,
    /// Subscriber → subscribed event or channel (§8.3 #13).
    SubscribesTo,
}

impl RelationKind {
    /// The canonical token of this kind, pinned by a test.
    ///
    /// The six pre-existing kinds reproduce the domain's frozen
    /// `EdgeKind::canonical_token`, because that spelling is what every stored edge
    /// digest already hashed.
    #[must_use]
    pub const fn canonical_token(self) -> &'static str {
        match self {
            Self::Contains => "contains",
            Self::Imports => "imports",
            Self::DependsOn => "dependson",
            Self::Declares => "declares",
            Self::Composes => "composes",
            Self::References => "references",
            Self::Calls => "calls",
            Self::Implements => "implements",
            Self::Extends => "extends",
            Self::Creates => "creates",
            Self::DelegatesTo => "delegatesto",
            Self::Emits => "emits",
            Self::SubscribesTo => "subscribesto",
        }
    }

    /// True when a syntax frontend in this tree can emit the kind today (§8.10).
    ///
    /// The other ten need a resolver (RFC-004), a manifest reader, or a language
    /// frontend that has not been written. Reporting it here keeps "declared in the
    /// schema" and "producible today" from being confused by a consumer.
    #[must_use]
    pub const fn has_producer_in_this_tree(self) -> bool {
        matches!(self, Self::Imports | Self::Declares | Self::References)
    }
}

impl CanonicalEncode for RelationKind {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_str(self.canonical_token());
    }
}

/// The identity of one relation, as raw bytes (§8.7).
///
/// Opaque and digest-backed like [`crate::fact::FactId`], with the same total order
/// over its bytes.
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
/// Source and target are raw digests of facts; the kind is the closed enum, so a
/// caller cannot pass a `Debug` rendering or a namespaced string into the derivation.
/// Resolution and attributes are deliberately absent: two relations differing only in
/// how they were resolved share an id (§8.3 invariant 1, FR-IR-016).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelationIdentity {
    /// Raw digest of the source fact.
    pub source: Digest,
    /// Raw digest of the target fact.
    pub target: Digest,
    /// The kind of relation.
    pub kind: RelationKind,
}

/// The identity of a relation, derived from its canonical inputs (§8.7).
///
/// Delegates to [`crate::identity::edge_id`] with the frozen token, so a relation fact
/// and the domain edge for the same triple are the same 32 bytes (module docs).
#[must_use]
pub fn relation_id(input: &RelationIdentity) -> Digest {
    edge_id(&EdgeIdentity {
        source: input.source.into(),
        target: input.target.into(),
        kind: input.kind.canonical_token(),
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

    /// Every token is the exact spelling the schema fixes; the six pre-existing kinds
    /// are the domain's frozen ones.
    #[test]
    fn test_relation_kind_canonical_tokens() {
        let expected = [
            (RelationKind::Contains, "contains"),
            (RelationKind::Imports, "imports"),
            (RelationKind::DependsOn, "dependson"),
            (RelationKind::Declares, "declares"),
            (RelationKind::Composes, "composes"),
            (RelationKind::References, "references"),
            (RelationKind::Calls, "calls"),
            (RelationKind::Implements, "implements"),
            (RelationKind::Extends, "extends"),
            (RelationKind::Creates, "creates"),
            (RelationKind::DelegatesTo, "delegatesto"),
            (RelationKind::Emits, "emits"),
            (RelationKind::SubscribesTo, "subscribesto"),
        ];

        for (kind, token) in expected {
            assert_eq!(kind.canonical_token(), token);
        }
    }

    /// The kind vocabulary is closed at thirteen and the producible subset is three.
    #[test]
    fn test_relation_kind_producer_coverage() {
        let producible: Vec<&str> = [
            RelationKind::Contains,
            RelationKind::Imports,
            RelationKind::DependsOn,
            RelationKind::Declares,
            RelationKind::Composes,
            RelationKind::References,
            RelationKind::Calls,
            RelationKind::Implements,
            RelationKind::Extends,
            RelationKind::Creates,
            RelationKind::DelegatesTo,
            RelationKind::Emits,
            RelationKind::SubscribesTo,
        ]
        .into_iter()
        .filter(|kind| kind.has_producer_in_this_tree())
        .map(|kind| kind.canonical_token())
        .collect();

        assert_eq!(producible, ["imports", "declares", "references"]);
    }

    /// The relation id is the frozen edge digest for the same triple: two ids for one
    /// relation would make the IR and the domain disagree.
    #[test]
    fn test_relation_id_is_the_frozen_edge_digest() {
        let input = RelationIdentity {
            source: file("crates/a/src/lib.rs"),
            target: file("crates/b/src/lib.rs"),
            kind: RelationKind::Imports,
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

    /// Every identity input participates in the digest.
    #[test]
    fn test_relation_id_covers_every_input() {
        let base = RelationIdentity {
            source: file("crates/a/src/lib.rs"),
            target: file("crates/b/src/lib.rs"),
            kind: RelationKind::Imports,
        };

        assert_ne!(
            relation_id(&base),
            relation_id(&RelationIdentity {
                source: base.source,
                target: base.source,
                kind: base.kind,
            })
        );
        assert_ne!(
            relation_id(&base),
            relation_id(&RelationIdentity {
                kind: RelationKind::References,
                ..base
            })
        );
    }

    /// Resolution is not an identity input, so refining it keeps the id (§8.3
    /// invariant 1): the same triple always derives the same bytes.
    #[test]
    fn test_relation_id_is_stable_across_derivations() {
        let input = RelationIdentity {
            source: file("crates/a/src/lib.rs"),
            target: file("crates/b/src/lib.rs"),
            kind: RelationKind::Declares,
        };

        assert_eq!(relation_id(&input), relation_id(&input));
    }
}
