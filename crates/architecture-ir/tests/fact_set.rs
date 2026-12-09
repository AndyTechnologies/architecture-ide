//! Canonical bytes, pinned hash and float rules of the `FactSet` document.
//!
//! These tests go through the public API only: the envelope's contract is that
//! equal logical content produces equal bytes and an equal hash, whatever the
//! construction order, and that a non-finite float cannot reach the encoding at
//! all (RFC-002 §8.12 invariant 2, FR-IR-017).
//!
//! The fixture is deliberately hostile to insertion order: its three facts are
//! inserted in an order that is **not** their id order, and every attribute map —
//! including the nested one — is inserted in an order that is not its key order.
//! An implementation that let insertion order (or a `HashMap`) reach the bytes
//! would fail `equal_fact_sets_encode_to_identical_bytes` and the pinned hash.

use architecture_ir::attribute::{AttributeMap, AttributeValue, FiniteFloat};
use architecture_ir::canonical::CanonicalEncode;
use architecture_ir::fact::{
    Fact, FactClass, FactId, FactMode, FactScope, FactSet, IR_SCHEMA_VERSION,
};
use architecture_ir::identity::Digest;

/// One fixture fact before it is turned into a [`Fact`]: the content is declared
/// once, and the construction order is a parameter, so the two builders below
/// cannot drift apart.
struct FixtureFact {
    id_byte: u8,
    class: FactClass,
    scope_key: &'static str,
    subject_key: &'static str,
    mode: FactMode,
    attributes: Vec<(&'static str, AttributeValue)>,
}

/// The three facts of the fixture, in the order they are *declared* here — which is
/// neither the insertion order of the unsorted builder nor the id order of the
/// sorted one.
fn fixture_facts() -> Vec<FixtureFact> {
    vec![
        FixtureFact {
            id_byte: 0x7f,
            class: FactClass::Entity,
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
        },
        FixtureFact {
            id_byte: 0x01,
            class: FactClass::Declaration,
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
        },
        FixtureFact {
            id_byte: 0x42,
            class: FactClass::Relation,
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

fn fact_id(byte: u8) -> FactId {
    FactId::from_bytes([byte; 32])
}

fn fact(fixture: &FixtureFact, reversed_attributes: bool) -> Fact {
    let mut attributes = fixture.attributes.clone();
    if reversed_attributes {
        attributes.reverse();
    }
    Fact {
        class: fixture.class,
        scope_key: fixture.scope_key.to_string(),
        subject_key: fixture.subject_key.to_string(),
        mode: fixture.mode,
        attributes: attribute_map(&attributes),
    }
}

fn scope() -> FactScope {
    FactScope {
        workspace: "/workspace".to_string(),
        snapshot: Digest::from_bytes([0x11; 32]),
    }
}

/// The same document, built by inserting the facts (0x7f, 0x01, 0x42) and every
/// attribute map in reverse order.
fn fact_set_inserted_unsorted() -> FactSet {
    let mut set = FactSet::new(scope());
    for fixture in &fixture_facts() {
        set.insert(fact_id(fixture.id_byte), fact(fixture, true));
    }
    set
}

/// The same document, built by inserting the facts in id order and every attribute
/// map in declaration order.
fn fact_set_inserted_sorted() -> FactSet {
    let mut set = FactSet::new(scope());
    let mut fixtures = fixture_facts();
    fixtures.sort_by_key(|fixture| fixture.id_byte);
    for fixture in &fixtures {
        set.insert(fact_id(fixture.id_byte), fact(fixture, false));
    }
    set
}

/// The fixture only proves ordering if its insertion order is not its key order.
#[test]
fn fixture_insertion_order_differs_from_fact_id_order() {
    let set = fact_set_inserted_unsorted();
    let keys: Vec<FactId> = set.facts.keys().copied().collect();

    // Inserted as 0x7f, 0x01, 0x42; iterated in id byte order.
    assert_eq!(keys, vec![fact_id(0x01), fact_id(0x42), fact_id(0x7f)]);
    assert_eq!(set.len(), 3);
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

/// The hash of a known `FactSet` is pinned. A mismatch means the canonical
/// encoding changed: either the layout was edited without a schema-version bump,
/// or an unordered container leaked into the bytes. The value is the BLAKE3 digest
/// of the 784 bytes the documented layout produces for this fixture, verified by
/// re-deriving the layout from the module documentation instead of from the
/// implementation.
#[test]
fn fact_set_golden_hash_is_pinned() {
    assert_eq!(
        fact_set_inserted_unsorted().canonical_hash().to_hex(),
        "5a3c135beed49e4713b26d7d6284759a591ab873570b495fdd9ddfec675f2042"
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

    assert_eq!(bytes.len(), 784);
    assert_eq!(
        hex::encode(&bytes),
        include_str!("fixtures/fact-set.golden.hex").trim()
    );
}

/// The schema version is on the document and is part of the hash input, and so is
/// the workspace/snapshot scope every fact is inherited from.
#[test]
fn schema_version_and_scope_participate_in_the_hash() {
    let base = fact_set_inserted_unsorted();
    let base_hash = base.canonical_hash();

    assert_eq!(IR_SCHEMA_VERSION, 1);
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
