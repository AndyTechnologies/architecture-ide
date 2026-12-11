//! The IR document envelope: a versioned, canonically encoded `FactSet`.
//!
//! Issue #23 asks for one versioned `FactSet` over `BTreeMap`, with finite floats, a
//! schema version and a serialization that compares byte for byte (RFC-002 §8.12,
//! FR-IR-017). This module is that envelope and nothing more:
//!
//! - [`FactSet`] is the document: the schema version, the scope every fact inherits
//!   and the facts in [`FactId`] order;
//! - [`Fact`] is a fact of the IR: the class, the two canonical keys, the mode, the
//!   typed attributes and the evidence that attributes it (§8.4);
//! - [`FactClass`] and [`FactMode`] are the two classifiers §8.1 requires of every
//!   fact (properties 1 and 6), with explicit canonical tokens pinned by a test;
//! - attributes are §8.12's typed metadata, owned by [`crate::attribute`];
//! - evidence records are §8.4's attribution, owned by [`crate::evidence`].
//!
//! # Deliberately absent, with the step that adds each
//!
//! A step listed here is not half-done: it does not exist in the tree, and this
//! document does not pretend otherwise.
//!
//! | Absent | Owner step | Consequence until it lands |
//! | --- | --- | --- |
//! | the thirteen relation kinds and the extended tier (§8.3) | IR-5 | the six core kinds are [`crate::relation::RelationKind`] and the deferred seven are data in [`crate::relation::DEFERRED_RELATION_KINDS`]; the relation record, the extended-kind registry and the extended tier's descriptors are still absent |
//! | `ResolutionFact` (§8.3 invariant 2) | IR-6 | — |
//! | derived relations (§8.5) | IR-7 | the envelope holds facts only, which is where derivations must stay |
//! | the four-axis version tuple and `IrDocumentId` (§8.6, §8.7) | IR-3 | the document carries the schema version alone; the identity scheme version is the first input of each derivation in [`crate::identity`], and the extractor and rule axes do not exist |
//! | the IR → `ArchitectureGraph` assembler | IR-9 | nothing consumes an IR fact yet |
//!
//! # Fact identity (§8.7, §11 IR-2)
//!
//! A [`FactId`] is derived from the fact's own content by [`fact_id`], over a
//! [`FactIdentity`] that holds exactly the inputs §8.7 lists for the class, in the
//! spec's order: the identity scheme version, the workspace id, the fact class, the
//! canonical scope key and the canonical subject key. Line numbers, wall clock,
//! memory addresses, traversal order, `HashMap` iteration order and `Debug`
//! formatting are excluded by construction — `class` is the enum, and its
//! [`FactClass::canonical_token`] is the only spelling that reaches the encoding.
//!
//! `mode`, `attributes` and `evidence` are **not** identity inputs, which is §8.7's
//! list read literally: the id names the assertion, so a refinement of the same
//! subject under the same keys keeps the id, a fact keeps its id across the snapshots
//! that re-derive it, and two producers asserting the same thing share one id and
//! therefore one fact with two evidence records (§8.4). §8.3 invariant 1 states the
//! same rule for relations (FR-IR-016).
//!
//! Only `FactId` is minted here. The other classes §8.7 lists are derived in the
//! module that owns their vocabulary, because the fact model cannot mint them without
//! it: [`crate::entity::entity_id`] takes an entity kind and a canonical coordinate,
//! [`crate::symbol::symbol_id`] takes a container, a symbol kind, a name and an
//! ordinal, and [`crate::relation::relation_id`] takes two fact digests and a kind
//! reference, core or extended. A [`Fact`] carries none of those — it now carries a
//! symbol kind, but no container entity id, no declared name on its own and no
//! ordinal — which is why they are still not derivable from it.
//!
//! | Not derived here | Blocked by | Why the fact model cannot mint it |
//! | --- | --- | --- |
//! | `ComponentId` | no step in §11 creates a component model | §8.2: a component owns no facts, so it cannot be minted from the fact model |
//! | `ResolutionFactId` | IR-6 | no `ResolutionFact` exists |
//! | `DerivedRelationId` | IR-7 | no derived relation, rule id or rule version exists |
//!
//! The scheme version is **not** bumped by any of this: each of those classes is a new
//! derivation with its own inputs, and none of them changes the inputs or the
//! encoding of an id that already exists (§8.6).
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
//!     symbol_kind              presence flag, then the length-prefixed canonical
//!                              kind token when the class is `symbol` (§8.2)
//!     scope_key                length-prefixed UTF-8
//!     subject_key              length-prefixed UTF-8
//!     mode                     length-prefixed canonical token
//!     attributes               attribute map encoding (§8.12)
//!     evidence                 8-byte count, then per record in set order:
//!         …                    one `Evidence` record (§8.4: kind, location,
//!                              producer, mode, content hash, optional rule and
//!                              input ids), as [`crate::evidence`] encodes it
//! ```
//!
//! Every collection in that layout is a [`BTreeMap`] or a [`BTreeSet`], so the order
//! is the key order and two equal documents encode to identical bytes (FR-IR-017).
//! The encoder stays total: it writes the count of whatever the value holds, and
//! §8.1 property 3 is enforced before the document is written — [`Fact::new`] rejects
//! a fact with no evidence and [`FactSet::insert`] rejects one that bypassed it —
//! never repaired while the document is written.
//!
//! # The symbol kind (§8.2, §8.7)
//!
//! A fact carries `symbol_kind: Option<SymbolKind>` and the field is set exactly when
//! its class is [`FactClass::Symbol`]: a symbol is a declaration *with a kind*, so
//! the kind is part of the assertion and not an optional annotation. Both construction
//! paths reject the two ways to disagree with that — a `Symbol` fact with no kind and
//! any other class carrying one — and a `Symbol` fact is built with
//! [`Fact::new_symbol`], because [`Fact::new`] has no kind to give it.
//!
//! It is **not** a `FactId` input: §8.7's row lists the class and the two canonical
//! keys, and the separate `SymbolId` row is what distinguishes two declarations of one
//! name by their kind.
//!
//! The field is additive, so it does not bump [`IR_SCHEMA_VERSION`]: §8.6's rule is
//! that only a removal, a rename or a change of meaning does. It does change the
//! canonical **bytes** of every document, exactly as §8.1 records for an added
//! section, so the golden fixture was regenerated from the implementation.
//!
//! # Identity encoding
//!
//! The identity of one fact is the BLAKE3 digest of
//! [`FactIdentity::canonical_bytes`](CanonicalEncode::canonical_bytes), which is
//! [`crate::canonical`]'s framing over these parts and nothing else:
//!
//! ```text
//! scheme version          1 raw byte, IDENTITY_SCHEME_VERSION
//! workspace                length-prefixed UTF-8
//! class                    length-prefixed canonical token
//! scope_key                length-prefixed UTF-8
//! subject_key              length-prefixed UTF-8
//! ```
//!
//! [`BTreeMap`]: std::collections::BTreeMap
//! [`BTreeSet`]: std::collections::BTreeSet

use crate::attribute::AttributeMap;
use crate::canonical::{CanonicalEncode, CanonicalEncoder};
use crate::evidence::Evidence;
use crate::identity::{Digest, IDENTITY_SCHEME_VERSION};
use crate::symbol::SymbolKind;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Version of the IR document schema (RFC-002 §8.6, "Schema version named,
/// 2026-12-09").
///
/// It was `1` at ratification and is `2` from the evidence step (IR-4): the evidence
/// section is a **mandatory** part of the document layout, so a document written under
/// `1` and one written under `2` are not the same shape. The owner of the IR schema
/// decided the bump on 2026-12-09, when nothing persisted a document yet, so one shape
/// was worth more than byte compatibility with a format nothing had written.
///
/// It is bumped **only** on an incompatible change to the fact shape — a removal, a
/// rename or a change of meaning — by the owner of the IR schema. An additive change
/// does not bump it. A metadata shape change is a schema-version event inside this
/// axis (§8.12 invariant 4), not a fifth version. The symbol kind is such an addition:
/// it changed the bytes of every document and left this number alone.
pub const IR_SCHEMA_VERSION: u32 = 2;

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
/// Derived from the fact's own content by [`fact_id`] over §8.7's inputs — scheme
/// version, workspace id, fact class, canonical scope key, canonical subject key — so
/// two callers that build the same logical fact get the same id whatever order they
/// build it in. The type is an opaque 32-byte digest that orders by its bytes, so the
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

/// Canonical identity inputs of one fact (RFC-002 §8.7).
///
/// The fields are `FactId`'s identity inputs in the spec's order, without the scheme
/// version, which the encoding prepends from [`IDENTITY_SCHEME_VERSION`].
///
/// `class` is the enum and not a `&str` token — the reverse of
/// [`crate::identity`]'s input structs, whose enums live in `architecture-domain` —
/// because the class vocabulary is owned here: a caller cannot pass a `Debug`
/// rendering, a serde spelling or a translated name, since
/// [`FactClass::canonical_token`] is the only writer of that field's bytes (§8.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FactIdentity<'a> {
    /// Normalized canonical workspace identity, the `FactScope::workspace` of the
    /// document the fact belongs to.
    pub workspace: &'a str,
    /// The class the fact belongs to.
    pub class: FactClass,
    /// Canonical scope key: a workspace-relative path or a package coordinate.
    pub scope_key: &'a str,
    /// Canonical subject key of the assertion.
    pub subject_key: &'a str,
}

impl CanonicalEncode for FactIdentity<'_> {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_u8(IDENTITY_SCHEME_VERSION);
        encoder.push_str(self.workspace);
        self.class.encode_canonical(encoder);
        encoder.push_str(self.scope_key);
        encoder.push_str(self.subject_key);
    }
}

/// The identity of a fact, derived from its canonical identity inputs (§8.7).
///
/// The scheme version leads, as it does for every derivation in
/// [`crate::identity`], so a construction change can revoke previously exported fact
/// ids (§8.6). Every part is length-prefixed, so a scope key or subject key that
/// contains the separator another derivation uses cannot collide here.
#[must_use]
pub fn fact_id(input: &FactIdentity<'_>) -> Digest {
    input.canonical_hash()
}

/// Rejected fact construction (§8.1 property 3, §8.4), and the one conflict
/// [`FactSet::insert`] refuses.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FactError {
    /// The fact carries no evidence record.
    #[error("a fact requires at least one evidence record")]
    MissingEvidence,
    /// The id is already recorded under another mode, which one assertion cannot be.
    #[error("a recorded fact cannot change mode from {stored:?} to {incoming:?}")]
    ModeConflict {
        /// The mode of the fact already recorded.
        stored: FactMode,
        /// The mode the rejected fact arrived with.
        incoming: FactMode,
    },
    /// An evidence record disagrees with the mode of the fact that carries it.
    #[error("a fact recorded as {fact:?} cannot carry {evidence:?} evidence")]
    EvidenceModeMismatch {
        /// The mode the fact declares (§8.1 property 6).
        fact: FactMode,
        /// The mode of the evidence record that disagrees.
        evidence: FactMode,
    },
    /// A `Symbol` fact carries no symbol kind, so it does not say what was declared.
    #[error("a symbol fact requires a symbol kind")]
    MissingSymbolKind,
    /// A fact of another class carries a symbol kind, which is a symbol's alone.
    #[error("a fact of class {class:?} cannot carry a symbol kind")]
    UnexpectedSymbolKind {
        /// The class that carried the kind.
        class: FactClass,
    },
}

/// A fact of the IR (§8.1).
///
/// It carries the six properties §8.1 requires: a class (typed), canonical keys from
/// which [`Fact::id`] derives the identity (identified), at least one evidence record
/// (attributed, §8.4), the workspace and snapshot inherited from the [`FactSet`] it
/// belongs to (scoped), recording once and correcting by supersession (immutable) and
/// a mode (mode-classified).
///
/// `scope_key` and `subject_key` are the canonical keys §8.7 lists as `FactId`'s
/// inputs: a workspace-relative path or package coordinate for the scope, and the
/// subject's canonical key. Neither is an absolute path, a line number or an address,
/// which §8.7 prohibits as identity inputs.
///
/// `symbol_kind` is set exactly when `class` is [`FactClass::Symbol`] (§8.2): a symbol
/// is a declaration with a kind, so the kind belongs to the assertion. It is not a
/// `FactId` input.
///
/// Build it with [`Fact::new`], which enforces §8.1 property 3, or with
/// [`Fact::new_symbol`] when the class is `Symbol`. The fields are public and the
/// struct literal still compiles, which is deliberate — a reader or a decoder has to
/// be able to write a fact it has already validated — but a producer takes one of the
/// constructors unless it has a reason it can state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    /// The class this fact belongs to.
    pub class: FactClass,
    /// What kind of declaration a `Symbol` fact asserts, and `None` for every other
    /// class (§8.2).
    pub symbol_kind: Option<SymbolKind>,
    /// Canonical scope key: a workspace-relative path or a package coordinate.
    pub scope_key: String,
    /// Canonical subject key of the assertion.
    pub subject_key: String,
    /// Whether the fact was extracted, declared, inferred or derived.
    pub mode: FactMode,
    /// Typed, key-ordered attributes (§8.12).
    pub attributes: AttributeMap,
    /// The evidence records that attribute this fact (§8.4).
    ///
    /// A set and not a list: evidence is additive and never replaced, so two
    /// frontends asserting the same thing produce one fact with two records, and the
    /// content order keeps the bytes independent of which producer ran first.
    pub evidence: BTreeSet<Evidence>,
}

impl Fact {
    /// Build a fact, rejecting one that carries no evidence (§8.1 property 3) and one
    /// of the five classes a symbol kind does not belong to.
    ///
    /// This is the documented construction path for everything but a `Symbol`: a fact
    /// is *attributed* or it is not a fact, and §8.4 requires at least one record.
    /// Nothing else is validated here, because nothing else can be wrong: the class
    /// and the mode are closed enums, the attribute map is already finite-and-ordered,
    /// and each [`Evidence`] enforced its own rules when it was built. A `Symbol` fact
    /// takes [`Fact::new_symbol`] — there is no symbol without a kind (§8.2).
    pub fn new(
        class: FactClass,
        scope_key: impl Into<String>,
        subject_key: impl Into<String>,
        mode: FactMode,
        attributes: AttributeMap,
        evidence: BTreeSet<Evidence>,
    ) -> Result<Self, FactError> {
        Self::build(
            class,
            None,
            scope_key,
            subject_key,
            mode,
            attributes,
            evidence,
        )
    }

    /// Build a `Symbol` fact of `kind` (§8.2).
    ///
    /// The class is `Symbol` by construction, because that is the only class a kind
    /// belongs to; every other rule is [`Fact::new`]'s.
    pub fn new_symbol(
        kind: SymbolKind,
        scope_key: impl Into<String>,
        subject_key: impl Into<String>,
        mode: FactMode,
        attributes: AttributeMap,
        evidence: BTreeSet<Evidence>,
    ) -> Result<Self, FactError> {
        Self::build(
            FactClass::Symbol,
            Some(kind),
            scope_key,
            subject_key,
            mode,
            attributes,
            evidence,
        )
    }

    /// The one construction path, so no caller can spell a fact the rules forbid.
    fn build(
        class: FactClass,
        symbol_kind: Option<SymbolKind>,
        scope_key: impl Into<String>,
        subject_key: impl Into<String>,
        mode: FactMode,
        attributes: AttributeMap,
        evidence: BTreeSet<Evidence>,
    ) -> Result<Self, FactError> {
        require_evidence(mode, &evidence)?;
        require_symbol_kind(class, symbol_kind)?;
        Ok(Self {
            class,
            symbol_kind,
            scope_key: scope_key.into(),
            subject_key: subject_key.into(),
            mode,
            attributes,
            evidence,
        })
    }

    /// This fact's identity inputs, scoped to `workspace` (§8.7).
    ///
    /// The workspace is a parameter and not a field because a fact inherits it from
    /// the document that holds it (§8.1 property 4; [`FactSet::scope`]).
    #[must_use]
    pub fn identity<'a>(&'a self, workspace: &'a str) -> FactIdentity<'a> {
        FactIdentity {
            workspace,
            class: self.class,
            scope_key: &self.scope_key,
            subject_key: &self.subject_key,
        }
    }

    /// This fact's id, derived from its content under `workspace` (§8.7).
    ///
    /// `mode`, `attributes` and `evidence` do not participate, so a fact that only
    /// refines how the same assertion was produced, what metadata it carries or who
    /// else asserts it keeps the id of the assertion.
    #[must_use]
    pub fn id(&self, workspace: &str) -> FactId {
        FactId::from(fact_id(&self.identity(workspace)))
    }
}

/// §8.1 property 3, in one place for both construction paths.
/// §8.1 property 3 and property 6 hold together: a fact carries at least one evidence
/// record, and every record carries the mode the fact is classified with. Two producers
/// agreeing on the assertion do not make it extracted *and* declared.
fn require_evidence(mode: FactMode, evidence: &BTreeSet<Evidence>) -> Result<(), FactError> {
    if evidence.is_empty() {
        return Err(FactError::MissingEvidence);
    }
    for record in evidence {
        if record.mode() != mode {
            return Err(FactError::EvidenceModeMismatch {
                fact: mode,
                evidence: record.mode(),
            });
        }
    }
    Ok(())
}

/// §8.2: the kind is set exactly when the class is a symbol. Two producers disagreeing
/// with that is not a refinement of the assertion, so it is refused.
fn require_symbol_kind(class: FactClass, kind: Option<SymbolKind>) -> Result<(), FactError> {
    match (class, kind) {
        (FactClass::Symbol, None) => Err(FactError::MissingSymbolKind),
        (FactClass::Symbol, Some(_)) | (_, None) => Ok(()),
        (class, Some(_)) => Err(FactError::UnexpectedSymbolKind { class }),
    }
}

impl CanonicalEncode for Fact {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        self.class.encode_canonical(encoder);
        match self.symbol_kind {
            Some(kind) => {
                encoder.push_bool(true);
                kind.encode_canonical(encoder);
            }
            None => encoder.push_bool(false),
        }
        encoder.push_str(&self.scope_key);
        encoder.push_str(&self.subject_key);
        self.mode.encode_canonical(encoder);
        self.attributes.encode_canonical(encoder);
        encoder.push_len(self.evidence.len());
        for record in &self.evidence {
            record.encode_canonical(encoder);
        }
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

    /// Record a fact, merging it into the fact already recorded under `id` and
    /// returning that recorded fact when the id was already present.
    ///
    /// Recording the same fact twice yields one identical record (FR-IR-001); a
    /// correction is a new fact plus a supersession record (M7), never an edit of a
    /// recorded one.
    ///
    /// §8.1 property 3 is enforced here as well as in [`Fact::new`], because the
    /// fields are public and a struct literal can bypass the constructor: a fact with
    /// no evidence is rejected, and the rejection is total — the document is left
    /// exactly as it was, not half-written. §8.2's symbol kind is enforced the same
    /// way and for the same reason.
    ///
    /// # Merging into a recorded id
    ///
    /// §8.4's "records are added and never replaced" is the one rule quoted here: the
    /// evidence sets are unioned, so two frontends asserting the same thing leave one
    /// fact with two records. The other three are this crate's decisions, not
    /// quotations. Attribute maps are unioned with the **stored** value winning on a
    /// shared key, because §8.3 lets two relations that differ only in attributes
    /// share an id and neither producer's key may be dropped. `scope_key` and
    /// `subject_key` are identity inputs (§8.7), so the stored ones are kept
    /// unverified: an id arriving with different keys is a caller error this does not
    /// police. A differing `mode` is rejected whole, because §8.1 property 6 gives a
    /// fact exactly one mode and one assertion cannot be both extracted and declared.
    pub fn insert(&mut self, id: FactId, fact: Fact) -> Result<Option<Fact>, FactError> {
        require_evidence(fact.mode, &fact.evidence)?;
        require_symbol_kind(fact.class, fact.symbol_kind)?;

        let Some(stored) = self.facts.get_mut(&id) else {
            self.facts.insert(id, fact);
            return Ok(None);
        };

        if stored.mode != fact.mode {
            return Err(FactError::ModeConflict {
                stored: stored.mode,
                incoming: fact.mode,
            });
        }

        let previous = stored.clone();
        stored.evidence.extend(fact.evidence);
        for (key, value) in fact.attributes.as_map() {
            if stored.attributes.get(key).is_none() {
                stored.attributes.insert(key.clone(), value.clone());
            }
        }
        Ok(Some(previous))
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

    /// One evidence record, enough for §8.1 property 3 and nothing more.
    fn evidence() -> Evidence {
        Evidence::new(
            crate::evidence::EvidenceKind::Syntax,
            crate::evidence::EvidenceLocation::new("scope", 0, 0, 1, 0).expect("ordered range"),
            crate::evidence::Producer::new("unit-test", "1").expect("attributed producer"),
            FactMode::Extracted,
            Digest::from_bytes([0x22; 32]),
            None,
            BTreeSet::new(),
        )
        .expect("extracted evidence is legal")
    }

    /// §8.1 property 3: a fact with no evidence is not a fact, and the constructor is
    /// where that is refused. The evidence set is kept as given, so the eventual set
    /// order is the only order the document can see.
    #[test]
    fn fact_new_requires_evidence() {
        assert_eq!(
            Fact::new(
                FactClass::Entity,
                "scope",
                "subject",
                FactMode::Extracted,
                AttributeMap::new(),
                BTreeSet::new(),
            ),
            Err(FactError::MissingEvidence)
        );

        let fact = Fact::new(
            FactClass::Entity,
            "scope",
            "subject",
            FactMode::Extracted,
            AttributeMap::new(),
            BTreeSet::from([evidence()]),
        )
        .expect("a fact with evidence is legal");
        assert_eq!(fact.evidence.len(), 1);
        assert_eq!(fact.scope_key, "scope");
        assert_eq!(fact.subject_key, "subject");
    }

    /// A new document starts at the current schema version and with no facts, and the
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
                    symbol_kind: None,
                    scope_key: format!("scope-{byte}"),
                    subject_key: "subject".to_string(),
                    mode: FactMode::Extracted,
                    attributes: AttributeMap::new(),
                    evidence: BTreeSet::from([evidence()]),
                },
            )
            .expect("the fact carries evidence");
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
            symbol_kind: None,
            scope_key: "scope".to_string(),
            subject_key: "subject".to_string(),
            mode: FactMode::Extracted,
            attributes: AttributeMap::new(),
            evidence: BTreeSet::from([evidence()]),
        };
        let base_bytes = base.canonical_bytes();

        let variants = [
            Fact {
                class: FactClass::Symbol,
                symbol_kind: Some(crate::symbol::SymbolKind::Function),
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
            Fact {
                evidence: BTreeSet::from([evidence(), second_evidence()]),
                ..base.clone()
            },
        ];

        for variant in &variants {
            assert_ne!(base_bytes, variant.canonical_bytes());
        }
    }

    /// The kind itself reaches the bytes: two `Symbol` facts with the same keys and
    /// different kinds are different documents, which is the whole point of carrying
    /// it (§8.2, §8.7).
    #[test]
    fn the_symbol_kind_participates_in_the_encoding() {
        let fact = |kind| {
            Fact::new_symbol(
                kind,
                "scope",
                "subject",
                FactMode::Extracted,
                AttributeMap::new(),
                BTreeSet::from([evidence()]),
            )
            .expect("a symbol fact with its kind is legal")
        };

        assert_ne!(
            fact(crate::symbol::SymbolKind::Struct).canonical_bytes(),
            fact(crate::symbol::SymbolKind::Function).canonical_bytes()
        );
        assert_ne!(
            fact(crate::symbol::SymbolKind::Struct).canonical_bytes(),
            Fact {
                symbol_kind: None,
                ..fact(crate::symbol::SymbolKind::Struct)
            }
            .canonical_bytes()
        );
    }

    /// A `Symbol` fact without a kind is not a fact of the class §8.2 defines, and the
    /// constructor refuses it instead of letting the kind default to something.
    #[test]
    fn a_symbol_fact_requires_its_kind() {
        assert_eq!(
            Fact::new(
                FactClass::Symbol,
                "scope",
                "subject",
                FactMode::Extracted,
                AttributeMap::new(),
                BTreeSet::from([evidence()]),
            ),
            Err(FactError::MissingSymbolKind)
        );

        let fact = Fact::new_symbol(
            crate::symbol::SymbolKind::Struct,
            "scope",
            "subject",
            FactMode::Extracted,
            AttributeMap::new(),
            BTreeSet::from([evidence()]),
        )
        .expect("a symbol fact with its kind is legal");
        assert_eq!(fact.class, FactClass::Symbol);
        assert_eq!(fact.symbol_kind, Some(crate::symbol::SymbolKind::Struct));
    }

    /// The kind is a symbol's alone: a fact of any other class carrying one is a
    /// producer error, and `insert` refuses it before it can reach the document.
    #[test]
    fn only_a_symbol_fact_carries_a_symbol_kind() {
        for class in [
            FactClass::Entity,
            FactClass::Declaration,
            FactClass::Relation,
            FactClass::Resolution,
            FactClass::Attribute,
        ] {
            let mut set = FactSet::new(FactScope {
                workspace: "/workspace".to_string(),
                snapshot: Digest::from_bytes([0x11; 32]),
            });
            let rejected = set.insert(
                FactId::from_bytes([0x99; 32]),
                Fact {
                    class,
                    symbol_kind: Some(crate::symbol::SymbolKind::Field),
                    scope_key: "scope".to_string(),
                    subject_key: "subject".to_string(),
                    mode: FactMode::Extracted,
                    attributes: AttributeMap::new(),
                    evidence: BTreeSet::from([evidence()]),
                },
            );

            assert_eq!(rejected, Err(FactError::UnexpectedSymbolKind { class }));
            assert!(
                set.is_empty(),
                "the rejection leaves the document unchanged"
            );
        }
    }

    /// A `Symbol` fact that bypassed the constructor is refused by the document too.
    #[test]
    fn a_recorded_symbol_fact_without_a_kind_is_rejected() {
        let mut set = FactSet::new(FactScope {
            workspace: "/workspace".to_string(),
            snapshot: Digest::from_bytes([0x11; 32]),
        });
        let rejected = set.insert(
            FactId::from_bytes([0x99; 32]),
            Fact {
                class: FactClass::Symbol,
                symbol_kind: None,
                scope_key: "scope".to_string(),
                subject_key: "subject".to_string(),
                mode: FactMode::Extracted,
                attributes: AttributeMap::new(),
                evidence: BTreeSet::from([evidence()]),
            },
        );

        assert_eq!(rejected, Err(FactError::MissingSymbolKind));
        assert!(set.is_empty());
    }

    /// A second, different record: the evidence set is part of the document, so a fact
    /// with one more producer's agreement is a different value and different bytes.
    fn second_evidence() -> Evidence {
        Evidence::new(
            crate::evidence::EvidenceKind::Manifest,
            crate::evidence::EvidenceLocation::new("Cargo.toml", 0, 0, 0, 4)
                .expect("ordered range"),
            crate::evidence::Producer::new("manifest-reader", "1").expect("attributed producer"),
            FactMode::Declared,
            Digest::from_bytes([0x33; 32]),
            None,
            BTreeSet::new(),
        )
        .expect("declared evidence is legal")
    }
}
