//! Two producers asserting one id (RFC-002 §8.4 "records are added and never
//! replaced", §8.3 "relations differing only in attributes share an id").
//!
//! These tests go through the public API only. The fixture is the finding's own
//! reproduction: the same id recorded twice, by two producers, with a different
//! evidence record each.

use architecture_ir::attribute::{AttributeMap, AttributeValue};
use architecture_ir::canonical::CanonicalEncode;
use architecture_ir::evidence::{Evidence, EvidenceKind, EvidenceLocation, Producer};
use architecture_ir::fact::{Fact, FactClass, FactError, FactId, FactMode, FactScope, FactSet};
use architecture_ir::identity::Digest;
use std::collections::BTreeSet;

const SCOPE_KEY: &str = "crates/architecture-ir/src/fact.rs";
const SUBJECT_KEY: &str = "crate:architecture_ir";

fn scope() -> FactScope {
    FactScope {
        workspace: "/workspace".to_string(),
        snapshot: Digest::from_bytes([0x11; 32]),
    }
}

fn fact_id(byte: u8) -> FactId {
    FactId::from_bytes([byte; 32])
}

fn attributes(pairs: &[(&str, AttributeValue)]) -> AttributeMap {
    let mut map = AttributeMap::new();
    for (key, value) in pairs {
        map.insert(*key, value.clone());
    }
    map
}

fn evidence_record(producer_id: &str, mode: FactMode, content_byte: u8) -> Evidence {
    Evidence::new(
        EvidenceKind::Syntax,
        EvidenceLocation::new(SCOPE_KEY, 0, 0, 1, 10).expect("the fixture range is ordered"),
        Producer::new(producer_id, "1.0.0").expect("the fixture producer is attributed"),
        mode,
        Digest::from_bytes([content_byte; 32]),
        None,
        BTreeSet::new(),
    )
    .expect("the fixture evidence satisfies §8.4")
}

fn fact(mode: FactMode, attributes: AttributeMap, records: [Evidence; 1]) -> Fact {
    Fact::new(
        FactClass::Entity,
        SCOPE_KEY,
        SUBJECT_KEY,
        mode,
        attributes,
        records.into_iter().collect(),
    )
    .expect("a fixture fact carries evidence")
}

/// The finding's reproduction: a second producer asserting the same assertion is a
/// second evidence record, not a replacement, so agreement stays visible.
#[test]
fn one_id_inserted_twice_holds_both_evidence_records() {
    let mut set = FactSet::new(scope());
    let id = fact_id(0x21);

    let first = fact(
        FactMode::Extracted,
        AttributeMap::new(),
        [evidence_record("ts-frontend", FactMode::Extracted, 0xa1)],
    );
    let second = fact(
        FactMode::Extracted,
        AttributeMap::new(),
        [evidence_record("rust-frontend", FactMode::Extracted, 0xa2)],
    );

    assert_eq!(set.insert(id, first.clone()), Ok(None));
    assert_eq!(set.insert(id, second), Ok(Some(first)));

    let stored = set.get(&id).expect("the fact is recorded");
    assert_eq!(set.len(), 1, "one id is one fact");

    let mut producers: Vec<&str> = stored
        .evidence
        .iter()
        .map(|record| record.producer().id())
        .collect();
    producers.sort_unstable();
    assert_eq!(producers, vec!["rust-frontend", "ts-frontend"]);
}

/// §8.3: two relations that differ only in attributes share an id, so the stored
/// fact keeps the keys only one producer carried. The overlap is the decision: the
/// value already stored wins.
#[test]
fn attributes_are_unioned_and_the_stored_value_wins() {
    let mut set = FactSet::new(scope());
    let id = fact_id(0x22);

    let first = fact(
        FactMode::Extracted,
        attributes(&[
            ("rust:visibility", AttributeValue::from("public")),
            ("rust:async", AttributeValue::from(true)),
        ]),
        [evidence_record("ts-frontend", FactMode::Extracted, 0xb1)],
    );
    let second = fact(
        FactMode::Extracted,
        attributes(&[
            ("rust:visibility", AttributeValue::from("private")),
            ("ts:type_only", AttributeValue::from(false)),
        ]),
        [evidence_record("ts-frontend", FactMode::Extracted, 0xb2)],
    );

    set.insert(id, first).expect("the first assertion is valid");
    set.insert(id, second)
        .expect("the second assertion is valid");

    let stored = set.get(&id).expect("the fact is recorded");
    assert_eq!(
        stored.attributes.get("rust:visibility"),
        Some(&AttributeValue::from("public")),
        "the stored value wins on a shared key"
    );
    assert_eq!(
        stored.attributes.get("rust:async"),
        Some(&AttributeValue::from(true)),
        "a key only the first producer carried survives"
    );
    assert_eq!(
        stored.attributes.get("ts:type_only"),
        Some(&AttributeValue::from(false)),
        "a key only the second producer carried is kept"
    );
    assert_eq!(stored.attributes.len(), 3);
    assert_eq!(stored.evidence.len(), 2);
}

/// One assertion cannot be both extracted and declared, so the whole insert is
/// rejected and the document is left byte-identical.
#[test]
fn a_differing_mode_is_rejected_and_leaves_the_set_byte_identical() {
    let mut set = FactSet::new(scope());
    let id = fact_id(0x23);

    let extracted = fact(
        FactMode::Extracted,
        attributes(&[("rust:visibility", AttributeValue::from("public"))]),
        [evidence_record("ts-frontend", FactMode::Extracted, 0xc1)],
    );
    set.insert(id, extracted)
        .expect("the first assertion is valid");

    let before_bytes = set.canonical_bytes();
    let before_facts: Vec<(FactId, Fact)> = set
        .iter()
        .map(|(recorded_id, recorded)| (*recorded_id, recorded.clone()))
        .collect();

    let declared = fact(
        FactMode::Declared,
        attributes(&[("cargo:kind", AttributeValue::from("normal"))]),
        [evidence_record(
            "cargo-manifest-reader",
            FactMode::Declared,
            0xc2,
        )],
    );
    assert_eq!(
        set.insert(id, declared),
        Err(FactError::ModeConflict {
            stored: FactMode::Extracted,
            incoming: FactMode::Declared,
        })
    );

    assert_eq!(set.len(), 1);
    assert_eq!(set.canonical_bytes(), before_bytes);
    assert_eq!(
        set.iter()
            .map(|(recorded_id, recorded)| (*recorded_id, recorded.clone()))
            .collect::<Vec<_>>(),
        before_facts
    );
}

/// §8.1 property 6 is one classifier per fact: an extracted fact cannot carry a
/// declared record, whichever path builds it.
#[test]
fn a_fact_and_its_evidence_cannot_disagree_about_the_mode() {
    let declared = evidence_record("manifest-reader", FactMode::Declared, 0x31);

    let built = Fact::new(
        FactClass::Entity,
        SCOPE_KEY,
        SUBJECT_KEY,
        FactMode::Extracted,
        AttributeMap::new(),
        BTreeSet::from([declared.clone()]),
    );

    assert_eq!(
        built.map(|_| ()),
        Err(FactError::EvidenceModeMismatch {
            fact: FactMode::Extracted,
            evidence: FactMode::Declared,
        })
    );

    let mut set = FactSet::new(scope());
    let mismatched = Fact {
        class: FactClass::Entity,
        symbol_kind: None,
        scope_key: SCOPE_KEY.to_string(),
        subject_key: SUBJECT_KEY.to_string(),
        mode: FactMode::Extracted,
        attributes: AttributeMap::new(),
        evidence: BTreeSet::from([declared]),
    };
    let before = set.canonical_bytes();

    assert_eq!(
        set.insert(fact_id(0x31), mismatched),
        Err(FactError::EvidenceModeMismatch {
            fact: FactMode::Extracted,
            evidence: FactMode::Declared,
        })
    );
    assert_eq!(set.canonical_bytes(), before);
    assert!(set.get(&fact_id(0x31)).is_none());
}
