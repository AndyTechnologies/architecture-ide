//! `architecture-ir` — canonical identity kernel of the Architecture IDE.
//!
//! Responsibility: derive the deterministic architecture identities (node, edge,
//! snapshot and warning) from primitives-only inputs. This crate owns the hashing
//! and the canonical encodings; the domain owns the identifier newtypes and stays
//! hashing-free.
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

pub mod identity;
