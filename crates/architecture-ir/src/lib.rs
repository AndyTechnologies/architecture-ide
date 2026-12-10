//! `architecture-ir` — canonical identity kernel of the Architecture IDE.
//!
//! Responsibility: derive the deterministic architecture identities (node, edge,
//! snapshot, warning and fact) from primitives-only inputs. This crate owns the
//! hashing and the canonical encodings; the domain owns the identifier newtypes and
//! stays hashing-free.
//!
//! Dependency direction: a leaf. It depends on **no workspace crate** and, in
//! particular, never on `architecture-domain` — DR-001 forbids the edge in both
//! directions, so no domain type may appear in a signature here. Signatures take
//! raw strings, raw digest bytes and the enum-free canonical tokens the caller
//! provides; functions return raw [`identity::Digest`] values (convertible to
//! `[u8; 32]`) or the canonical warning string.
//!
//! The only path from a derived value to a domain id is the caller's seam, for
//! example `NodeId::from_bytes(architecture_ir::identity::node_id(&input).into())`.
//!
//! It also owns the canonical IR document (RFC-002 §11 IR-1): the versioned
//! [`fact::FactSet`] envelope, its typed attributes (§8.12) and the canonical byte
//! encoding the determinism contract compares (FR-IR-017); and, from IR-2, the
//! derivation of a fact's identity from its own content (§8.7), so a producer can mint
//! a [`fact::FactId`] instead of being handed 32 bytes. From issue #63 it also owns
//! the typed vocabularies and identities the fact classes need — [`entity`],
//! [`symbol`] and [`relation`] — because §8.7 puts the derivation here and never in
//! the domain (DR-001). From IR-4 it owns [`evidence`]: the record that attributes a
//! fact to a producer, a rule, a place in content and the ids it read (§8.4), carried
//! on [`fact::Fact`] and encoded with the document. The steps RFC-002 §11 schedules
//! beyond that — the version tuple and `IrDocumentId`, the relation record and the
//! extended tier, derived relations and the migration bridge — do not exist here, and
//! each module names the step that adds it.

pub mod attribute;
pub mod canonical;
pub mod entity;
pub mod evidence;
pub mod fact;
pub mod identity;
pub mod relation;
pub mod symbol;
