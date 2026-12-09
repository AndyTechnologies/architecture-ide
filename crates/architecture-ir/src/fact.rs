//! The IR document envelope: a versioned, canonically encoded `FactSet`.
//!
//! Issue #23 asks for one versioned `FactSet` over `BTreeMap`, with finite floats, a
//! schema version and a serialization that compares byte for byte (RFC-002 §8.12,
//! FR-IR-017). This module is that envelope and nothing more:
//!
//! - [`FactSet`] is the document: the schema version, the scope every fact inherits
//!   and the facts in [`FactId`] order;
//! - [`Fact`] is the **IR-1 skeleton** of a fact (§11 IR-1, "fact-class types");
//! - [`FactClass`] and [`FactMode`] are the two classifiers §8.1 requires of every
//!   fact (properties 1 and 6), with explicit canonical tokens pinned by a test;
//! - attributes are §8.12's typed metadata, owned by [`crate::attribute`].
//!
//! # Deliberately absent, with the step that adds each
//!
//! A step listed here is not half-done: it does not exist in the tree, and this
//! document does not pretend otherwise.
//!
//! | Absent | Owner step | Consequence until it lands |
//! | --- | --- | --- |
//! | evidence records (§8.4): producer id + version, rule id + version, mode, content hash, input ids | IR-4 | §8.1 property 3 ("attributed") is not enforceable, so a fact in this envelope carries no evidence yet. Adding the field is additive, so it does not bump the schema version (§8.6) |
//! | the thirteen relation kinds and the extended tier (§8.3) | IR-5 | [`FactClass::Relation`] names the class without the relation record |
//! | `ResolutionFact` (§8.3 invariant 2) | IR-6 | — |
//! | derived relations (§8.5) | IR-7 | the envelope holds facts only, which is where derivations must stay |
//! | the four-axis version tuple and `IrDocumentId` (§8.6, §8.7) | IR-3 | the document carries the schema version alone; the identity scheme version is the first input of each derivation in [`crate::identity`], and the extractor and rule axes do not exist |
//! | fact-level identity derivation (`FactId` per §8.7) | IR-2 | the id class exists as an opaque 32-byte digest; **the derivation does not**, and no scheme version is bumped here |
//! | the IR → `ArchitectureGraph` assembler | IR-9 | nothing consumes an IR fact yet |
//!
//! # Document encoding
//!
//! Framing primitives are specified in [`crate::canonical`]; this is the layout on top
//! of them, and it is what the golden hash test pins:
//!
//! ```text
//! "architecture-ir:fact-set"   length-prefixed UTF-8 tag, so two document kinds
//!                              can never encode to the same bytes
//! schema_version               u32, big-endian
//! scope.workspace              length-prefixed UTF-8
//! scope.snapshot               32 raw bytes
//! facts                        8-byte count, then per entry in FactId byte order:
//!     id                       32 raw bytes
//!     class                    length-prefixed canonical token
//!     scope_key                length-prefixed UTF-8
//!     subject_key              length-prefixed UTF-8
//!     mode                     length-prefixed canonical token
//!     attributes               attribute map encoding (§8.12)
//! ```
//!
//! Every collection in that layout is a [`BTreeMap`], so the order is the key order
//! and two equal documents encode to identical bytes (FR-IR-017).
//!
//! [`BTreeMap`]: std::collections::BTreeMap

use crate::attribute::AttributeMap;
use crate::canonical::{CanonicalEncode, CanonicalEncoder};
use crate::identity::Digest;
use std::collections::BTreeMap;
use std::fmt;

/// Version of the IR document schema (RFC-002 §8.6, "Schema version named,
/// 2026-12-09").
///
/// It is `1` at ratification and is bumped **only** on an incompatible change to the
/// fact shape — a removal, a rename or a change of meaning — by the owner of the IR
/// schema. An additive change does not bump it. A metadata shape change is a
/// schema-version event inside this axis (§8.12 invariant 4), not a fifth version.
pub const IR_SCHEMA_VERSION: u32 = 1;

/// Domain separator of the document encoding.
///
/// Two document kinds must never hash alike, so the tag is the first field instead of
/// being implied by the reader.
pub const FACT_SET_DOCUMENT_TAG: &str = "architecture-ir:fact-set";

/// The scope every fact in a [`FactSet`] inherits: one workspace, one snapshot.
///
/// §8.1 property 4 ("scoped") and §8.4's rule that `snapshot_id` "is not repeated per
/// record: it is on the IR document, and facts inherit it". The workspace is a raw
/// string for the same reason every [`crate::identity`] input is primitives-only: no
/// model type may appear in this crate (DR-001).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactScope {
    /// Normalized canonical workspace identity.
    pub workspace: String,
    /// Snapshot whose inventory produced these facts.
    pub snapshot: Digest,
}

/// The identity of one fact, as raw bytes.
///
/// This is the id **class** of §8.7 and not its derivation: the derivation
/// (`scheme version, workspace id, fact class, canonical scope key, canonical subject
/// key`) belongs to IR-2, which also owns the identity-scheme bump, and neither
/// exists here. The type is an opaque 32-byte digest that orders by its bytes, so the
/// envelope has a total order and no caller can substitute an incidental one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FactId(Digest);

impl FactId {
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

impl From<Digest> for FactId {
    fn from(digest: Digest) -> Self {
        Self(digest)
    }
}

impl From<FactId> for Digest {
    fn from(id: FactId) -> Self {
        id.0
    }
}

impl fmt::Display for FactId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.to_hex())
    }
}

impl CanonicalEncode for FactId {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_digest(&self.0);
    }
}

/// The fact class of §8.1.
///
/// A fact is typed: exactly one of these six classes (§8.1 property 1). The set is the
/// table's, closed and exhaustive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FactClass {
    /// A structural thing exists with a kind and a scope.
    Entity,
    /// A declaration exists inside a container.
    Symbol,
    /// A manifest declares something.
    Declaration,
    /// A source-level relation holds between two identified things.
    Relation,
    /// A reference resolves, or does not, to a target.
    Resolution,
    /// A typed attribute holds for an identified thing.
    Attribute,
}

impl FactClass {
    /// The canonical token of this class, pinned by a test.
    ///
    /// The token is explicit rather than derived from `Debug` formatting: §8.7
    /// records `format!("{:?}", …)` as a verified weakness, because renaming a
    /// variant then silently changes every identity that hashed it.
    #[must_use]
    pub const fn canonical_token(self) -> &'static str {
        match self {
            Self::Entity => "entity",
            Self::Symbol => "symbol",
            Self::Declaration => "declaration",
            Self::Relation => "relation",
            Self::Resolution => "resolution",
            Self::Attribute => "attribute",
        }
    }
}

impl CanonicalEncode for FactClass {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_str(self.canonical_token());
    }
}

/// Whether a fact was extracted, declared, inferred or derived (§8.1 property 6,
/// FR-IR-018).
///
/// The vocabulary is the one §8.4 gives the evidence record's `mode`; when IR-4 lands
/// evidence, this classifier is what a cache compares so that an inference is never
/// mistaken for an extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FactMode {
    /// Read directly from analysed source.
    Extracted,
    /// Read from a manifest declaration.
    Declared,
    /// Produced by inference over other facts.
    Inferred,
    /// Produced by a rule (§8.5). Never a legal input to the extracted-fact path.
    Derived,
}

impl FactMode {
    /// The canonical token of this mode, pinned by a test.
    #[must_use]
    pub const fn canonical_token(self) -> &'static str {
        match self {
            Self::Extracted => "extracted",
            Self::Declared => "declared",
            Self::Inferred => "inferred",
            Self::Derived => "derived",
        }
    }
}

impl CanonicalEncode for FactMode {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_str(self.canonical_token());
    }
}

/// The IR-1 skeleton of one fact.
///
/// It carries what §8.1's first, second, fourth, fifth and sixth properties need at
/// this stage — a class, a canonical scope key, a canonical subject key, a mode and
/// its typed attributes — and it inherits the workspace and the snapshot from the
/// [`FactSet`] it belongs to (§8.1 property 4, §8.4).
///
/// `scope_key` and `subject_key` are the canonical keys §8.7 lists as `FactId`'s
/// inputs: a workspace-relative path or package coordinate for the scope, and the
/// subject's canonical key. Neither is an absolute path, a line number or an address,
/// which §8.7 prohibits as identity inputs.
///
/// Evidence (§8.4) is **not** here yet; see the module documentation for the step that
/// adds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    /// The class this fact belongs to.
    pub class: FactClass,
    /// Canonical scope key: a workspace-relative path or a package coordinate.
    pub scope_key: String,
    /// Canonical subject key of the assertion.
    pub subject_key: String,
    /// Whether the fact was extracted, declared, inferred or derived.
    pub mode: FactMode,
    /// Typed, key-ordered attributes (§8.12).
    pub attributes: AttributeMap,
}

impl CanonicalEncode for Fact {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        self.class.encode_canonical(encoder);
        encoder.push_str(&self.scope_key);
        encoder.push_str(&self.subject_key);
        self.mode.encode_canonical(encoder);
        self.attributes.encode_canonical(encoder);
    }
}

/// A versioned set of IR facts: the IR document envelope.
///
/// The facts are a [`BTreeMap`], so iteration is [`FactId`] byte order and the
/// canonical bytes do not depend on the order the facts were recorded in
/// (FR-IR-017, NFR-IR-001). Two sets with equal content are equal values and equal
/// bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactSet {
    /// The schema version this document was produced under.
    ///
    /// New documents use [`IR_SCHEMA_VERSION`]; the field is a value so that a reader
    /// can decode a document produced under another version instead of guessing.
    pub schema_version: u32,
    /// The workspace and snapshot every fact belongs to.
    pub scope: FactScope,
    /// The facts, ordered by id.
    pub facts: BTreeMap<FactId, Fact>,
}

impl FactSet {
    /// An empty document for `scope`, stamped with [`IR_SCHEMA_VERSION`].
    #[must_use]
    pub fn new(scope: FactScope) -> Self {
        Self {
            schema_version: IR_SCHEMA_VERSION,
            scope,
            facts: BTreeMap::new(),
        }
    }

    /// Record a fact, returning the fact it replaced.
    ///
    /// Recording the same fact twice yields one identical record (FR-IR-001); a
    /// correction is a new fact plus a supersession record (M7), never an edit of a
    /// recorded one.
    pub fn insert(&mut self, id: FactId, fact: Fact) -> Option<Fact> {
        self.facts.insert(id, fact)
    }

    /// The fact recorded under `id`, if any.
    #[must_use]
    pub fn get(&self, id: &FactId) -> Option<&Fact> {
        self.facts.get(id)
    }

    /// Number of recorded facts.
    #[must_use]
    pub fn len(&self) -> usize {
        self.facts.len()
    }

    /// Whether no fact is recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.facts.is_empty()
    }

    /// Iterate the facts in [`FactId`] order.
    pub fn iter(&self) -> impl Iterator<Item = (&FactId, &Fact)> {
        self.facts.iter()
    }
}

impl CanonicalEncode for FactSet {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_str(FACT_SET_DOCUMENT_TAG);
        encoder.push_u32(self.schema_version);
        encoder.push_str(&self.scope.workspace);
        encoder.push_digest(&self.scope.snapshot);
        encoder.push_len(self.facts.len());
        for (id, fact) in &self.facts {
            id.encode_canonical(encoder);
            fact.encode_canonical(encoder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The class tokens are the pinned vocabulary of §8.1's table. A rename here
    /// changes every document that encoded the token, so it must fail a test rather
    /// than a reader's expectation.
    #[test]
    fn fact_class_tokens_are_pinned() {
        let tokens: Vec<&str> = [
            FactClass::Entity,
            FactClass::Symbol,
            FactClass::Declaration,
            FactClass::Relation,
            FactClass::Resolution,
            FactClass::Attribute,
        ]
        .iter()
        .map(|class| class.canonical_token())
        .collect();

        assert_eq!(
            tokens,
            vec![
                "entity",
                "symbol",
                "declaration",
                "relation",
                "resolution",
                "attribute"
            ]
        );
    }

    /// The mode tokens are the four of §8.4/FR-IR-018, in lowercase.
    #[test]
    fn fact_mode_tokens_are_pinned() {
        let tokens: Vec<&str> = [
            FactMode::Extracted,
            FactMode::Declared,
            FactMode::Inferred,
            FactMode::Derived,
        ]
        .iter()
        .map(|mode| mode.canonical_token())
        .collect();

        assert_eq!(tokens, vec!["extracted", "declared", "inferred", "derived"]);
    }

    /// A new document starts at the ratified schema version and with no facts, and the
    /// id orders by its bytes rather than by insertion.
    #[test]
    fn new_fact_set_is_versioned_and_ordered_by_id() {
        let mut set = FactSet::new(FactScope {
            workspace: "/workspace".to_string(),
            snapshot: Digest::from_bytes([0x11; 32]),
        });
        assert_eq!(set.schema_version, IR_SCHEMA_VERSION);
        assert!(set.is_empty());

        for byte in [0x7f_u8, 0x01, 0x42] {
            set.insert(
                FactId::from_bytes([byte; 32]),
                Fact {
                    class: FactClass::Entity,
                    scope_key: format!("scope-{byte}"),
                    subject_key: "subject".to_string(),
                    mode: FactMode::Extracted,
                    attributes: AttributeMap::new(),
                },
            );
        }

        assert_eq!(set.len(), 3);
        let ids: Vec<u8> = set.iter().map(|(id, _)| id.as_bytes()[0]).collect();
        assert_eq!(ids, vec![0x01, 0x42, 0x7f]);
        assert!(set.get(&FactId::from_bytes([0x42; 32])).is_some());
        assert_eq!(FactId::from_bytes([0xab; 32]).to_hex(), "ab".repeat(32));
    }

    /// Every fact field reaches the canonical bytes: if one stopped participating, the
    /// document hash would stop distinguishing two different documents.
    #[test]
    fn every_fact_field_participates_in_the_encoding() {
        let base = Fact {
            class: FactClass::Entity,
            scope_key: "scope".to_string(),
            subject_key: "subject".to_string(),
            mode: FactMode::Extracted,
            attributes: AttributeMap::new(),
        };
        let base_bytes = base.canonical_bytes();

        let variants = [
            Fact {
                class: FactClass::Symbol,
                ..base.clone()
            },
            Fact {
                scope_key: "other-scope".to_string(),
                ..base.clone()
            },
            Fact {
                subject_key: "other-subject".to_string(),
                ..base.clone()
            },
            Fact {
                mode: FactMode::Derived,
                ..base.clone()
            },
            Fact {
                attributes: AttributeMap::from_iter([(
                    "rust:visibility".to_string(),
                    crate::attribute::AttributeValue::from("public"),
                )]),
                ..base.clone()
            },
        ];

        for variant in &variants {
            assert_ne!(base_bytes, variant.canonical_bytes());
        }
    }
}
