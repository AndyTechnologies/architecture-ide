//! Content-derived fact identity (RFC-002 §8.7, §11 IR-2).
//!
//! `FactId` is derived from its own canonical inputs — scheme version, workspace id,
//! fact class, canonical scope key, canonical subject key — so two callers that build
//! the same logical fact get the same id, whatever order they build it in. These
//! tests go through the public API only: the derivation is observable as an id, and
//! the encoding under it is pinned byte by byte so a framing change cannot hide
//! behind a different digest.
//!
//! The fixture is deliberately hostile to construction order, as IR-1's
//! `tests/fact_set.rs` is: the attribute map and the evidence set (§8.4) are each
//! built twice in two different orders, and the two facts must be equal values with
//! equal ids.

use architecture_ir::attribute::{AttributeMap, AttributeValue};
use architecture_ir::canonical::CanonicalEncode;
use architecture_ir::evidence::{Evidence, EvidenceKind, EvidenceLocation, Producer};
use architecture_ir::fact::{
    Fact, FactClass, FactId, FactIdentity, FactMode, FactScope, FactSet, fact_id,
};
use architecture_ir::identity::{Digest, IDENTITY_SCHEME_VERSION};
use architecture_ir::symbol::SymbolKind;
use std::collections::BTreeSet;

/// The workspace every fixture fact is scoped to. `FactScope::workspace` is the
/// "normalized canonical workspace identity" that §8.7's `FactId` row calls
/// `workspace id`.
const WORKSPACE: &str = "/workspace";

/// The canonical scope key of the fixture: a workspace-relative path.
const SCOPE_KEY: &str = "crates/architecture-ir/src/lib.rs";

/// The canonical subject key of the fixture: a package coordinate.
const SUBJECT_KEY: &str = "crate:architecture_ir";

/// An attribute map built by inserting `pairs` in the order given.
fn attributes(pairs: &[(&str, AttributeValue)]) -> AttributeMap {
    let mut map = AttributeMap::new();
    for (key, value) in pairs {
        map.insert(*key, value.clone());
    }
    map
}

/// The fixture fact, with its attributes and its evidence set inserted in declaration
/// order.
fn base_fact() -> Fact {
    Fact::new(
        FactClass::Entity,
        SCOPE_KEY,
        SUBJECT_KEY,
        FactMode::Extracted,
        attributes(&[
            ("ir:absent", AttributeValue::Null),
            (
                "ir:nested",
                AttributeValue::from(attributes(&[
                    ("ir:inner", AttributeValue::from(7_i64)),
                    ("rust:async", AttributeValue::from(true)),
                ])),
            ),
            ("rust:visibility", AttributeValue::from("public")),
        ]),
        BTreeSet::from([syntax_evidence(), manifest_evidence()]),
    )
    .expect("the fixture fact carries evidence")
}

/// The evidence read from the syntax tree of the analysed file, which §8.4's set
/// orders first because its kind sorts first.
fn syntax_evidence() -> Evidence {
    Evidence::new(
        EvidenceKind::Syntax,
        EvidenceLocation::new(SCOPE_KEY, 0, 0, 3, 0).expect("an ordered range"),
        Producer::new("ts-frontend", "1.0.0").expect("an attributed producer"),
        FactMode::Extracted,
        Digest::from_bytes([0x31; 32]),
        None,
        BTreeSet::new(),
    )
    .expect("extracted evidence without a rule is legal")
}

/// A second evidence record of the same fact: evidence is additive, never replaced
/// (§8.4), and the set orders by content rather than by arrival.
fn manifest_evidence() -> Evidence {
    Evidence::new(
        EvidenceKind::Manifest,
        EvidenceLocation::new("Cargo.toml", 1, 0, 1, 24).expect("an ordered range"),
        Producer::new("cargo-manifest-reader", "1.2.0").expect("an attributed producer"),
        FactMode::Extracted,
        Digest::from_bytes([0x32; 32]),
        None,
        BTreeSet::new(),
    )
    .expect("extracted evidence without a rule is legal")
}

/// A third record, for the proof that evidence is not an identity input: adding one
/// more producer's agreement leaves the assertion's id alone.
fn semantic_evidence() -> Evidence {
    Evidence::new(
        EvidenceKind::Semantic,
        EvidenceLocation::new(SCOPE_KEY, 12, 4, 12, 31).expect("an ordered range"),
        Producer::new("semantic-analyzer", "2.0.0").expect("an attributed producer"),
        FactMode::Inferred,
        Digest::from_bytes([0x33; 32]),
        None,
        BTreeSet::new(),
    )
    .expect("inferred evidence is not constrained by IR-4")
}

/// The same fixture fact, with every attribute map and the evidence set built in
/// reverse order.
fn base_fact_reversed_order() -> Fact {
    Fact::new(
        FactClass::Entity,
        SCOPE_KEY,
        SUBJECT_KEY,
        FactMode::Extracted,
        attributes(&[
            ("rust:visibility", AttributeValue::from("public")),
            (
                "ir:nested",
                AttributeValue::from(attributes(&[
                    ("rust:async", AttributeValue::from(true)),
                    ("ir:inner", AttributeValue::from(7_i64)),
                ])),
            ),
            ("ir:absent", AttributeValue::Null),
        ]),
        BTreeSet::from([manifest_evidence(), syntax_evidence()]),
    )
    .expect("the fixture fact carries evidence")
}

/// Same logical fact, different construction order: the same id. The id is a
/// function of content and never of insertion order, so a `HashMap` reaching the
/// derivation fails here (§8.7, FR-IR-017).
#[test]
fn equal_facts_derive_equal_ids_whatever_the_construction_order() {
    let forward = base_fact();
    let reversed = base_fact_reversed_order();

    assert_eq!(forward, reversed);
    assert_eq!(forward.canonical_bytes(), reversed.canonical_bytes());
    assert_eq!(forward.id(WORKSPACE), reversed.id(WORKSPACE));

    // The evidence hostility is real: the reversed builder filled the set in the
    // opposite order to the one the set iterates in, and both facts carry every
    // record.
    assert_eq!(forward.evidence.len(), 2);
    let inserted_reversed: Vec<&str> = ["cargo-manifest-reader", "ts-frontend"].to_vec();
    let iterated: Vec<&str> = forward
        .evidence
        .iter()
        .map(|record| record.producer().id())
        .collect();
    assert_ne!(inserted_reversed, iterated);

    // The fact-level convenience and the explicit input struct are the same
    // derivation, not two.
    assert_eq!(
        fact_id(&forward.identity(WORKSPACE)),
        forward.id(WORKSPACE).digest()
    );

    // Ids are content-derived, so recording the same fact twice is idempotent and a
    // different fact gets a different id.
    assert_ne!(
        forward.id(WORKSPACE),
        Fact {
            subject_key: "crate:other".to_string(),
            ..base_fact()
        }
        .id(WORKSPACE)
    );
    assert_ne!(forward.id(WORKSPACE), FactId::from_bytes([0x00; 32]));
}

/// Every identity input of §8.7's `FactId` row participates: the workspace id, the
/// fact class, the canonical scope key and the canonical subject key. A field that
/// stopped participating would let two different facts share one id.
#[test]
fn fact_id_covers_every_identity_input_of_the_spec() {
    let base = base_fact();
    let base_id = base.id(WORKSPACE);

    // workspace id
    assert_ne!(base_id, base.id("/other-workspace"));

    // fact class: every other class of §8.1 separates, with identical keys.
    for class in [
        FactClass::Symbol,
        FactClass::Declaration,
        FactClass::Relation,
        FactClass::Resolution,
        FactClass::Attribute,
    ] {
        let other = Fact {
            class,
            ..base_fact()
        };
        assert_ne!(
            base_id,
            other.id(WORKSPACE),
            "class {} shares an id with entity",
            class.canonical_token()
        );
    }

    // canonical scope key
    assert_ne!(
        base_id,
        Fact {
            scope_key: "Cargo.toml".to_string(),
            ..base_fact()
        }
        .id(WORKSPACE)
    );

    // canonical subject key
    assert_ne!(
        base_id,
        Fact {
            subject_key: "package:architecture-ir".to_string(),
            ..base_fact()
        }
        .id(WORKSPACE)
    );
}

/// `mode`, `attributes` and `evidence` are **not** identity inputs: §8.7's `FactId`
/// row lists scheme version, workspace id, fact class, canonical scope key and
/// canonical subject key, and nothing else. The id names the assertion, so an
/// inference about the same subject under the same keys keeps the id of the
/// extraction it refines — the same rule §8.3 invariant 1 states for relations
/// (FR-IR-016) — and two producers asserting the same relation share one id with two
/// evidence records (§8.4) instead of minting two facts.
#[test]
fn mode_attributes_and_evidence_are_not_identity_inputs() {
    let base = base_fact();
    let base_id = base.id(WORKSPACE);

    let derived = Fact {
        mode: FactMode::Derived,
        ..base_fact()
    };
    let attributed = Fact {
        attributes: attributes(&[("rust:visibility", AttributeValue::from("private"))]),
        ..base_fact()
    };
    let corroborated = Fact {
        evidence: BTreeSet::from([syntax_evidence(), manifest_evidence(), semantic_evidence()]),
        ..base_fact()
    };

    assert_ne!(base, derived);
    assert_ne!(base, attributed);
    assert_ne!(base.evidence.len(), corroborated.evidence.len());
    assert_eq!(base_id, derived.id(WORKSPACE));
    assert_eq!(base_id, attributed.id(WORKSPACE));
    assert_eq!(base_id, corroborated.id(WORKSPACE));

    // The snapshot is not an identity input either: it scopes the document (§8.1
    // property 4) and the fact keeps its id across snapshots.
    let mut first = FactSet::new(FactScope {
        workspace: WORKSPACE.to_string(),
        snapshot: Digest::from_bytes([0x11; 32]),
    });
    let mut second = FactSet::new(FactScope {
        workspace: WORKSPACE.to_string(),
        snapshot: Digest::from_bytes([0x22; 32]),
    });
    first
        .insert(base.id(&first.scope.workspace), base_fact())
        .expect("the fixture fact carries evidence");
    second
        .insert(base.id(&second.scope.workspace), base_fact())
        .expect("the fixture fact carries evidence");

    assert_eq!(first.iter().next(), second.iter().next());
}

/// The symbol kind is **not** a `FactId` input either, and §8.7's `FactId` row is the
/// reason: its inputs are the class and the two canonical keys. Two declarations of
/// one module that share a name and differ only in kind therefore share a fact id,
/// which is the collapse §8.7's separate `SymbolId` row (container, symbol kind, name,
/// ordinal) exists to break. Carrying the kind must not move this id.
#[test]
fn the_symbol_kind_is_not_a_fact_id_input() {
    let symbol = |kind| {
        Fact::new_symbol(
            kind,
            SCOPE_KEY,
            "crate::Point",
            FactMode::Extracted,
            AttributeMap::new(),
            BTreeSet::from([syntax_evidence()]),
        )
        .expect("a symbol fact with its kind is legal")
    };

    let structure = symbol(SymbolKind::Struct);
    let function = symbol(SymbolKind::Function);

    assert_ne!(structure, function);
    assert_ne!(structure.canonical_bytes(), function.canonical_bytes());
    assert_eq!(structure.id(WORKSPACE), function.id(WORKSPACE));
    assert_eq!(
        fact_id(&structure.identity(WORKSPACE)),
        fact_id(&function.identity(WORKSPACE))
    );
}

/// The derivation is the documented layout and nothing else, so it is pinned byte by
/// byte — `vec![IDENTITY_SCHEME_VERSION]`, then each part length-prefixed with an
/// 8-byte big-endian byte count ([`architecture_ir::canonical`]'s framing):
///
/// ```text
/// scheme version          1 raw byte (§8.6: the first input of every derivation)
/// workspace id            length-prefixed UTF-8
/// fact class token        length-prefixed UTF-8, the explicit `canonical_token`
/// canonical scope key     length-prefixed UTF-8
/// canonical subject key   length-prefixed UTF-8
/// ```
///
/// The class token is the pinned lowercase `canonical_token` and **not** a `Debug`
/// rendering: §8.7 lists `format!("{:?}", …)` as a verified weakness of the identity
/// it replaces, and a rename of a variant would silently move every id. The length
/// prefixes are what make the framing unambiguous — a scope key ending in `|` cannot
/// collide with a different split — and they also mean a Debug rendering of the same
/// width would not be caught by length, only by this byte comparison.
#[test]
fn fact_identity_encoding_is_the_documented_layout() {
    let fact = base_fact();
    let identity: FactIdentity<'_> = fact.identity(WORKSPACE);

    let mut expected = vec![IDENTITY_SCHEME_VERSION];
    expected.extend_from_slice(&10_u64.to_be_bytes());
    expected.extend_from_slice(b"/workspace");
    expected.extend_from_slice(&6_u64.to_be_bytes());
    expected.extend_from_slice(b"entity");
    expected.extend_from_slice(&33_u64.to_be_bytes());
    expected.extend_from_slice(b"crates/architecture-ir/src/lib.rs");
    expected.extend_from_slice(&21_u64.to_be_bytes());
    expected.extend_from_slice(b"crate:architecture_ir");

    assert_eq!(identity.canonical_bytes(), expected);
    assert_eq!(identity.canonical_bytes().len(), 103);
    assert_eq!(IDENTITY_SCHEME_VERSION, 1);

    // The class reaches the encoding as its explicit token, so the two spellings the
    // IR must never confuse — the canonical token and the variant name — differ.
    assert_ne!(
        FactClass::Entity.canonical_token().as_bytes(),
        b"Entity".as_slice()
    );
}

/// The golden id of the fixture fact: known content in, known id out. The value is
/// the BLAKE3 digest of the 103 canonical bytes pinned by
/// [`fact_identity_encoding_is_the_documented_layout`], read independently of the
/// derivation function.
///
/// **What would change it:** any change to an identity input, to its order, or to
/// the framing — that is an identity-scheme change by §8.6's rule ("any change to
/// inputs or encoding bumps it and invalidates stored ids") and must arrive as a
/// deliberate `IDENTITY_SCHEME_VERSION` bump, never as an edit of this literal. A
/// failure here with the scheme version unchanged means the derivation moved.
#[test]
fn fact_id_golden() {
    assert_eq!(
        base_fact().id(WORKSPACE).to_hex(),
        "a9f29bf52806ef1d85939be75d444a61fe49a2adb9ad99f29b3cb69f813da436"
    );
}

/// A derived id is what keys the document: `FactSet` is a `BTreeMap<FactId, Fact>`
/// (§11 IR-1), so minting a fact means deriving its id and inserting under it.
#[test]
fn a_derived_fact_id_keys_the_document() {
    let mut set = FactSet::new(FactScope {
        workspace: WORKSPACE.to_string(),
        snapshot: Digest::from_bytes([0x11; 32]),
    });
    let fact = base_fact();
    let id = fact.id(&set.scope.workspace);

    assert_eq!(set.insert(id, fact.clone()), Ok(None));
    assert_eq!(set.get(&id), Some(&fact));
    assert_eq!(set.len(), 1);

    // Recording the same fact twice yields one identical record (FR-IR-001).
    assert_eq!(set.insert(id, fact.clone()), Ok(Some(fact)));
    assert_eq!(set.len(), 1);

    // The envelope orders by id bytes, not by insertion.
    let other = Fact {
        subject_key: "crate:other".to_string(),
        ..base_fact()
    };
    let other_id = other.id(&set.scope.workspace);
    assert_ne!(id, other_id);
    set.insert(other_id, other)
        .expect("the fixture fact carries evidence");
    let ids: Vec<FactId> = set.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, {
        let mut sorted = vec![id, other_id];
        sorted.sort();
        sorted
    });
}
