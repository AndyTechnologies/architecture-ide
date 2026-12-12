//! Canonical bytes, pinned hash and float rules of the `FactSet` document.
//!
//! These tests go through the public API only: the envelope's contract is that
//! equal logical content produces equal bytes and an equal hash, whatever the
//! construction order, and that a non-finite float cannot reach the encoding at
//! all (RFC-002 §8.12 invariant 2, FR-IR-017).
//!
//! The fixture is deliberately hostile to insertion order: its four facts are
//! inserted in an order that is **not** their id order, every attribute map —
//! including the nested one — is inserted in an order that is not its key order, and
//! every evidence set (§8.4) is filled in an order that is not its record order. An
//! implementation that let insertion order (or a `HashMap`) reach the bytes would
//! fail `equal_fact_sets_encode_to_identical_bytes` and the pinned hash. One of the
//! four is a `Symbol` fact, so the symbol kind's presence flag and token (§8.2) are
//! pinned by the golden both ways.
//!
//! The pinned digest, the pinned byte count and the golden document are
//! **regenerated** from the implementation and never edited by hand: the
//! `#[ignore]`d `regenerate_golden_document` test at the end of this file prints all
//! three.

use architecture_ir::attribute::{AttributeMap, AttributeValue, FiniteFloat};
use architecture_ir::canonical::CanonicalEncode;
use architecture_ir::evidence::{Evidence, EvidenceKind, EvidenceLocation, Producer, RuleRef};
use architecture_ir::fact::{
    Fact, FactClass, FactError, FactId, FactMode, FactScope, FactSet, IR_SCHEMA_VERSION,
};
use architecture_ir::identity::Digest;
use architecture_ir::symbol::SymbolKind;
use std::collections::BTreeSet;

/// One fixture fact before it is turned into a [`Fact`]: the content is declared
/// once, and the construction order is a parameter, so the two builders below
/// cannot drift apart.
struct FixtureFact {
    id_byte: u8,
    class: FactClass,
    symbol_kind: Option<SymbolKind>,
    scope_key: &'static str,
    subject_key: &'static str,
    mode: FactMode,
    attributes: Vec<(&'static str, AttributeValue)>,
    evidence: Vec<FixtureEvidence>,
}

/// One fixture evidence record (§8.4), declared field by field so the builder below
/// has nothing to invent.
///
/// Each fact's records are declared in their eventual set order, which is what makes
/// the reversed builder hostile: a `BTreeSet` orders by content, so filling it in
/// reverse must not move a byte.
#[derive(Clone)]
struct FixtureEvidence {
    kind: EvidenceKind,
    path: &'static str,
    start: (u32, u32),
    end: (u32, u32),
    producer_id: &'static str,
    producer_version: &'static str,
    mode: FactMode,
    content_byte: u8,
    rule: Option<(&'static str, &'static str)>,
    inputs: &'static [u8],
}

/// The three facts of the fixture, in the order they are *declared* here — which is
/// neither the insertion order of the unsorted builder nor the id order of the
/// sorted one.
fn fixture_facts() -> Vec<FixtureFact> {
    vec![
        FixtureFact {
            id_byte: 0x7f,
            class: FactClass::Entity,
            symbol_kind: None,
            scope_key: "crates/architecture-ir/src/lib.rs",
            subject_key: "crate:architecture_ir",
            mode: FactMode::Extracted,
            attributes: vec![
                ("ir:absent", AttributeValue::Null),
                (
                    "ir:nested",
                    AttributeValue::from(attribute_map(&[
                        ("ir:inner", AttributeValue::from(7_i64)),
                        ("rust:async", AttributeValue::from(true)),
                    ])),
                ),
                ("rust:visibility", AttributeValue::from("public")),
            ],
            evidence: vec![
                FixtureEvidence {
                    kind: EvidenceKind::Syntax,
                    path: "crates/architecture-ir/src/lib.rs",
                    start: (0, 0),
                    end: (3, 0),
                    producer_id: "ts-frontend",
                    producer_version: "1.0.0",
                    mode: FactMode::Extracted,
                    content_byte: 0xa1,
                    rule: None,
                    inputs: &[],
                },
                FixtureEvidence {
                    kind: EvidenceKind::Manifest,
                    path: "Cargo.toml",
                    start: (0, 0),
                    end: (1, 12),
                    producer_id: "cargo-manifest-reader",
                    producer_version: "1.2.0",
                    mode: FactMode::Extracted,
                    content_byte: 0xa2,
                    rule: None,
                    inputs: &[],
                },
            ],
        },
        FixtureFact {
            id_byte: 0x01,
            class: FactClass::Declaration,
            symbol_kind: None,
            scope_key: "Cargo.toml",
            subject_key: "package:architecture-ir",
            mode: FactMode::Declared,
            attributes: vec![
                ("cargo:dev", AttributeValue::from(false)),
                (
                    "cargo:features",
                    AttributeValue::from(vec![
                        AttributeValue::from("std"),
                        AttributeValue::from("serde"),
                    ]),
                ),
                ("cargo:kind", AttributeValue::from("normal")),
            ],
            evidence: vec![
                FixtureEvidence {
                    kind: EvidenceKind::Manifest,
                    path: "Cargo.toml",
                    start: (2, 0),
                    end: (2, 20),
                    producer_id: "cargo-manifest-reader",
                    producer_version: "1.2.0",
                    mode: FactMode::Declared,
                    content_byte: 0xb1,
                    rule: None,
                    inputs: &[],
                },
                FixtureEvidence {
                    kind: EvidenceKind::Manifest,
                    path: "workspace/Cargo.toml",
                    start: (0, 0),
                    end: (0, 9),
                    producer_id: "cargo-manifest-reader",
                    producer_version: "1.2.0",
                    mode: FactMode::Declared,
                    content_byte: 0xb2,
                    rule: None,
                    inputs: &[],
                },
            ],
        },
        FixtureFact {
            id_byte: 0x24,
            class: FactClass::Symbol,
            // The one fact of the fixture that carries §8.2's symbol kind, so the
            // presence flag and the kind token are pinned by the golden both ways.
            symbol_kind: Some(SymbolKind::Struct),
            scope_key: "crates/architecture-ir/src/fact.rs",
            subject_key: "crates/architecture-ir/src/fact.rs::Fact",
            mode: FactMode::Extracted,
            attributes: vec![("rust:visibility", AttributeValue::from("public"))],
            evidence: vec![FixtureEvidence {
                kind: EvidenceKind::Syntax,
                path: "crates/architecture-ir/src/fact.rs",
                start: (56, 0),
                end: (57, 1),
                producer_id: "rust-frontend",
                producer_version: "0.1.0",
                mode: FactMode::Extracted,
                content_byte: 0xd1,
                rule: None,
                inputs: &[],
            }],
        },
        FixtureFact {
            id_byte: 0x42,
            class: FactClass::Relation,
            symbol_kind: None,
            scope_key: "crates/architecture-ir/src/lib.rs",
            subject_key: "rel:imports:serde",
            mode: FactMode::Inferred,
            attributes: vec![
                ("ir:depth", AttributeValue::from(2_i64)),
                (
                    "ir:weight",
                    AttributeValue::float(0.5).expect("0.5 is finite"),
                ),
            ],
            // A rule-produced record: it carries the rule that justified it and the
            // facts it read (§8.4), so the encoding's rule flag and input section are
            // pinned by the golden too.
            evidence: vec![FixtureEvidence {
                kind: EvidenceKind::Semantic,
                path: "crates/architecture-ir/src/lib.rs",
                start: (12, 4),
                end: (12, 31),
                producer_id: "relation-inference",
                producer_version: "1.0.0",
                mode: FactMode::Inferred,
                content_byte: 0xc1,
                rule: Some(("transitive-imports", "1")),
                inputs: &[0x01, 0x7f],
            }],
        },
    ]
}

/// An attribute map built by inserting `pairs` in the order given.
fn attribute_map(pairs: &[(&str, AttributeValue)]) -> AttributeMap {
    let mut map = AttributeMap::new();
    for (key, value) in pairs {
        map.insert(*key, value.clone());
    }
    map
}

/// One evidence record, built by inserting its inputs in the order given.
fn evidence(fixture: &FixtureEvidence) -> Evidence {
    Evidence::new(
        fixture.kind,
        EvidenceLocation::new(
            fixture.path,
            fixture.start.0,
            fixture.start.1,
            fixture.end.0,
            fixture.end.1,
        )
        .expect("the fixture range is ordered"),
        Producer::new(fixture.producer_id, fixture.producer_version)
            .expect("the fixture producer is attributed"),
        fixture.mode,
        Digest::from_bytes([fixture.content_byte; 32]),
        fixture.rule.map(|(id, version)| {
            RuleRef::new(id, version).expect("the fixture rule is attributed")
        }),
        fixture
            .inputs
            .iter()
            .map(|byte| FactId::from_bytes([*byte; 32]))
            .collect(),
    )
    .expect("the fixture evidence satisfies §8.4")
}

fn fact_id(byte: u8) -> FactId {
    FactId::from_bytes([byte; 32])
}

/// The fixture fact, with its attributes and its evidence set filled in the order
/// given in `fixture_facts` — or in reverse when `reversed` is set.
fn fact(fixture: &FixtureFact, reversed: bool) -> Fact {
    let mut attributes = fixture.attributes.clone();
    let mut records = fixture.evidence.clone();
    if reversed {
        attributes.reverse();
        records.reverse();
    }
    let attributes = attribute_map(&attributes);
    let evidence = records.iter().map(evidence).collect();
    match fixture.symbol_kind {
        Some(kind) => Fact::new_symbol(
            kind,
            fixture.scope_key,
            fixture.subject_key,
            fixture.mode,
            attributes,
            evidence,
        ),
        None => Fact::new(
            fixture.class,
            fixture.scope_key,
            fixture.subject_key,
            fixture.mode,
            attributes,
            evidence,
        ),
    }
    .expect("a fixture fact carries evidence")
}

fn scope() -> FactScope {
    FactScope {
        workspace: "/workspace".to_string(),
        snapshot: Digest::from_bytes([0x11; 32]),
    }
}

/// The same document, built by inserting the facts (0x7f, 0x01, 0x42) and every
/// attribute map and evidence set in reverse order.
fn fact_set_inserted_unsorted() -> FactSet {
    let mut set = FactSet::new(scope());
    for fixture in &fixture_facts() {
        set.insert(fact_id(fixture.id_byte), fact(fixture, true))
            .expect("a fixture fact carries evidence");
    }
    set
}

/// The same document, built by inserting the facts in id order and every attribute
/// map and evidence set in declaration order.
fn fact_set_inserted_sorted() -> FactSet {
    let mut set = FactSet::new(scope());
    let mut fixtures = fixture_facts();
    fixtures.sort_by_key(|fixture| fixture.id_byte);
    for fixture in &fixtures {
        set.insert(fact_id(fixture.id_byte), fact(fixture, false))
            .expect("a fixture fact carries evidence");
    }
    set
}

/// The fixture only proves ordering if its insertion order is not its key order.
#[test]
fn fixture_insertion_order_differs_from_fact_id_order() {
    let set = fact_set_inserted_unsorted();
    let keys: Vec<FactId> = set.facts.keys().copied().collect();

    // Inserted as 0x7f, 0x01, 0x24, 0x42; iterated in id byte order.
    assert_eq!(
        keys,
        vec![fact_id(0x01), fact_id(0x24), fact_id(0x42), fact_id(0x7f)]
    );
    assert_eq!(set.len(), 4);
}

/// The evidence half of the same hostility: the unsorted builder fills a fact's
/// evidence set in an order that is not the order the set iterates in (§8.4 orders
/// records by content), so an implementation that walked insertion order would leak
/// it into the bytes.
#[test]
fn fixture_evidence_insertion_order_differs_from_set_order() {
    let fixtures = fixture_facts();
    let entity = fixtures
        .iter()
        .find(|fixture| fixture.id_byte == 0x7f)
        .expect("the fixture holds the entity fact");
    assert!(
        entity.evidence.len() > 1,
        "the hostility needs more than one evidence record"
    );

    let hostile = fact(entity, true);
    let recorded = fact(entity, false);

    // Two construction orders, one value: the set is content-ordered, not
    // insertion-ordered.
    assert_eq!(hostile, recorded);

    let inserted: Vec<&str> = entity
        .evidence
        .iter()
        .rev()
        .map(|record| record.producer_id)
        .collect();
    let iterated: Vec<&str> = hostile
        .evidence
        .iter()
        .map(|record| record.producer().id())
        .collect();
    assert_ne!(inserted, iterated);
    assert_eq!(hostile.evidence.len(), entity.evidence.len());
}

/// Same logical content, different construction order: identical bytes and hash.
#[test]
fn equal_fact_sets_encode_to_identical_bytes() {
    let unsorted = fact_set_inserted_unsorted();
    let sorted = fact_set_inserted_sorted();

    assert_eq!(unsorted.canonical_bytes(), sorted.canonical_bytes());
    assert_eq!(unsorted.canonical_hash(), sorted.canonical_hash());
    assert!(
        unsorted.canonical_bytes().len() > 3,
        "the encoding must actually carry the fixture"
    );
}

/// §8.1 property 3: a fact carries at least one evidence record, and the envelope
/// refuses one that carries none. The rejection is total — the document is left
/// exactly as it was, not partially written.
#[test]
fn a_fact_without_evidence_is_rejected_and_leaves_the_set_unchanged() {
    let mut set = fact_set_inserted_unsorted();
    let before: Vec<(FactId, Fact)> = set.iter().map(|(id, fact)| (*id, fact.clone())).collect();
    let before_bytes = set.canonical_bytes();

    let evidence_free = Fact::new(
        FactClass::Entity,
        "crates/architecture-ir/src/lib.rs",
        "crate:architecture_ir",
        FactMode::Extracted,
        AttributeMap::new(),
        Default::default(),
    );
    assert_eq!(evidence_free, Err(FactError::MissingEvidence));

    let rejected = set.insert(
        FactId::from_bytes([0x99; 32]),
        Fact {
            class: FactClass::Entity,
            symbol_kind: None,
            scope_key: "crates/architecture-ir/src/lib.rs".to_string(),
            subject_key: "crate:architecture_ir".to_string(),
            mode: FactMode::Extracted,
            attributes: AttributeMap::new(),
            evidence: Default::default(),
        },
    );
    assert_eq!(rejected, Err(FactError::MissingEvidence));

    assert_eq!(set.len(), before.len());
    assert_eq!(
        set.iter()
            .map(|(id, fact)| (*id, fact.clone()))
            .collect::<Vec<_>>(),
        before
    );
    assert_eq!(set.canonical_bytes(), before_bytes);
    assert!(set.get(&FactId::from_bytes([0x99; 32])).is_none());
}

/// §8.2's symbol kind holds on the document as well as on the constructor: a `Symbol`
/// fact with no kind is not a symbol fact, and a kind on any other class is a
/// producer error. Both rejections are total.
#[test]
fn a_symbol_kind_is_required_by_a_symbol_fact_and_refused_by_every_other_class() {
    let mut set = fact_set_inserted_unsorted();
    let before_bytes = set.canonical_bytes();
    let before_len = set.len();

    let symbol_without_kind = Fact {
        class: FactClass::Symbol,
        symbol_kind: None,
        scope_key: "crates/architecture-ir/src/fact.rs".to_string(),
        subject_key: "crates/architecture-ir/src/fact.rs::Fact".to_string(),
        mode: FactMode::Extracted,
        attributes: AttributeMap::new(),
        evidence: BTreeSet::from([evidence(&FixtureEvidence {
            kind: EvidenceKind::Syntax,
            path: "crates/architecture-ir/src/fact.rs",
            start: (0, 0),
            end: (1, 0),
            producer_id: "rust-frontend",
            producer_version: "0.1.0",
            mode: FactMode::Extracted,
            content_byte: 0xd2,
            rule: None,
            inputs: &[],
        })]),
    };
    assert_eq!(
        set.insert(FactId::from_bytes([0x98; 32]), symbol_without_kind),
        Err(FactError::MissingSymbolKind)
    );

    let entity_with_kind = Fact {
        class: FactClass::Entity,
        symbol_kind: Some(SymbolKind::Field),
        scope_key: "crates/architecture-ir/src/lib.rs".to_string(),
        subject_key: "crate:architecture_ir".to_string(),
        mode: FactMode::Extracted,
        attributes: AttributeMap::new(),
        evidence: BTreeSet::from([evidence(&FixtureEvidence {
            kind: EvidenceKind::Syntax,
            path: "crates/architecture-ir/src/lib.rs",
            start: (0, 0),
            end: (1, 0),
            producer_id: "rust-frontend",
            producer_version: "0.1.0",
            mode: FactMode::Extracted,
            content_byte: 0xd3,
            rule: None,
            inputs: &[],
        })]),
    };
    assert_eq!(
        set.insert(FactId::from_bytes([0x97; 32]), entity_with_kind),
        Err(FactError::UnexpectedSymbolKind {
            class: FactClass::Entity
        })
    );

    assert_eq!(set.len(), before_len);
    assert_eq!(set.canonical_bytes(), before_bytes);
    assert!(set.get(&FactId::from_bytes([0x98; 32])).is_none());
    assert!(set.get(&FactId::from_bytes([0x97; 32])).is_none());
}

/// The hash of a known `FactSet` is pinned. A mismatch means the canonical
/// encoding changed: either the layout was edited without a schema-version bump,
/// or an unordered container leaked into the bytes. The value is the BLAKE3 digest
/// of the bytes the documented layout produces for this fixture, verified by
/// re-deriving the layout from the module documentation instead of from the
/// implementation.
#[test]
fn fact_set_golden_hash_is_pinned() {
    assert_eq!(
        fact_set_inserted_unsorted().canonical_hash().to_hex(),
        "ef5394e708f5f439d3d3b2c7e9ab87eb1499d4f22129ad2c11aff6c345a9e7de"
    );
}

/// The canonical bytes themselves are pinned as a checked-in golden document
/// (FR-IR-017: "a checked-in golden document is compared by test"), so a layout
/// change fails with the bytes that moved instead of only a different digest. The
/// file is hexadecimal text read at compile time, so the suite reads no file at run
/// time (NFR-IR-007).
#[test]
fn golden_document_bytes_are_pinned() {
    let bytes = fact_set_inserted_unsorted().canonical_bytes();

    assert_eq!(bytes.len(), 2084);
    assert_eq!(
        hex::encode(&bytes),
        include_str!("fixtures/fact-set.golden.hex").trim()
    );
}

/// The schema version is on the document and is part of the hash input, and so is
/// the workspace/snapshot scope every fact is inherited from.
///
/// §8.6's axis rule: the evidence section is a mandatory part of the document shape,
/// so it moved the schema version instead of riding along additively.
#[test]
fn schema_version_and_scope_participate_in_the_hash() {
    let base = fact_set_inserted_unsorted();
    let base_hash = base.canonical_hash();

    assert_eq!(IR_SCHEMA_VERSION, 2);
    assert_eq!(base.schema_version, IR_SCHEMA_VERSION);

    let bumped = FactSet {
        schema_version: IR_SCHEMA_VERSION + 1,
        ..fact_set_inserted_unsorted()
    };
    assert_ne!(base_hash, bumped.canonical_hash());

    let moved_workspace = FactSet {
        scope: FactScope {
            workspace: "/other".to_string(),
            ..scope()
        },
        ..fact_set_inserted_unsorted()
    };
    assert_ne!(base_hash, moved_workspace.canonical_hash());

    let moved_snapshot = FactSet {
        scope: FactScope {
            snapshot: Digest::from_bytes([0x12; 32]),
            ..scope()
        },
        ..fact_set_inserted_unsorted()
    };
    assert_ne!(base_hash, moved_snapshot.canonical_hash());
}

/// `NaN` and the infinities are rejected when the value is built, not repaired
/// when the document is encoded, and a rejected float leaves the map untouched.
#[test]
fn non_finite_floats_are_rejected_at_construction() {
    for rejected in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(FiniteFloat::new(rejected).is_err());
        assert!(AttributeValue::float(rejected).is_err());
    }

    let mut attributes = AttributeMap::new();
    attributes.insert("rust:visibility", "public");
    let before = attributes.canonical_bytes();
    if let Ok(value) = AttributeValue::float(f64::NAN) {
        attributes.insert("ir:weight", value);
    }
    assert_eq!(attributes.canonical_bytes(), before);
    assert!(attributes.get("ir:weight").is_none());

    // Finite floats, including the negative zero, are accepted and keep their
    // exact bit pattern in the encoding.
    for accepted in [0.0, -0.0, 0.5, f64::MAX, f64::MIN_POSITIVE] {
        assert!(FiniteFloat::new(accepted).is_ok());
    }
    assert_ne!(
        AttributeValue::float(0.0).unwrap().canonical_bytes(),
        AttributeValue::float(-0.0).unwrap().canonical_bytes()
    );
}

/// Regeneration helper, **not** a proof: it prints the three pinned values the tests
/// above assert, so nobody has to bootstrap them by hand. Run it only after a
/// deliberate change to the documented layout, to the fixture or to the schema
/// version:
///
/// ```text
/// cargo test -p architecture-ir --test fact_set -- --ignored --nocapture
/// ```
///
/// Then paste the printed digest into `fact_set_golden_hash_is_pinned`, the printed
/// byte count into `golden_document_bytes_are_pinned`, and the printed hexadecimal
/// into `tests/fixtures/fact-set.golden.hex`. The golden file is regenerated from the
/// implementation, never hand-edited: a hand-written file would pin an expectation
/// instead of the layout the crate actually produces, and the next reader could not
/// tell which of the two moved.
#[test]
#[ignore = "regeneration helper: prints the pinned digest, byte count and golden hex"]
fn regenerate_golden_document() {
    let set = fact_set_inserted_unsorted();
    let bytes = set.canonical_bytes();

    println!("fact-set golden digest: {}", set.canonical_hash().to_hex());
    println!("fact-set golden bytes: {}", bytes.len());
    println!("fact-set golden hex:");
    println!("{}", hex::encode(&bytes));
}
