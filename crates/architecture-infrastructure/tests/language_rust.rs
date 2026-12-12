//! The Rust frontend against fixtures on disk: golden facts, the emitted kind set per
//! construct, and the partial-parse path (RFC-003 §8.3, §8.7).
//!
//! The expected files are the whole fact list, sorted so the diff of a behaviour change
//! is one line and not a reordering. Nothing here selects a frontend: the fixture is
//! read, handed over exactly as the indexer would, and the result is compared.

use architecture_application::ports::{
    LanguageFrontend, ParseRecord, ParseStatus, ScopeKeys, SourceInput,
};
use architecture_infrastructure::language::rust::RustFrontend;
use architecture_ir::attribute::AttributeValue;
use architecture_ir::fact::{Fact, FactClass, FactScope, FactSet};
use architecture_ir::identity::Digest;
use std::path::{Path, PathBuf};

/// The fixture directory of this crate's own `tests/`.
fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rust")
}

fn read(relative: &str) -> String {
    let path = fixtures().join(relative);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn keys(module_path: &str, packages: &[&str]) -> ScopeKeys {
    ScopeKeys {
        scope_key: module_path.replace("::", "/") + ".rs",
        module_path: module_path.to_string(),
        packages: packages
            .iter()
            .map(|package| (*package).to_string())
            .collect(),
    }
}

/// Extract one fixture with the production frontend.
fn extract(
    relative: &str,
    module_path: &str,
    packages: &[&str],
) -> (RustFrontend, ParseRecord, Vec<Fact>) {
    let content = read(relative);
    let scope = keys(module_path, packages);
    let frontend = RustFrontend::new();
    let extracted = frontend.extract(
        SourceInput {
            path: &scope.scope_key,
            content: &content,
        },
        &scope,
    );
    (frontend, extracted.parse, extracted.facts)
}

/// Render one attribute value canonically enough to be reviewed in a golden file.
fn render_value(value: &AttributeValue) -> String {
    match value {
        AttributeValue::Null => "null".to_string(),
        AttributeValue::Bool(flag) => flag.to_string(),
        AttributeValue::Int(number) => number.to_string(),
        AttributeValue::Float(number) => number.get().to_string(),
        AttributeValue::Str(text) => text.clone(),
        AttributeValue::List(values) => format!(
            "[{}]",
            values
                .iter()
                .map(render_value)
                .collect::<Vec<_>>()
                .join(",")
        ),
        AttributeValue::Nested(map) => format!(
            "{{{}}}",
            map.iter()
                .map(|(key, value)| format!("{key}={}", render_value(value)))
                .collect::<Vec<_>>()
                .join(";")
        ),
    }
}

/// The tag of a fact: its class, or the relation kind its canonical key names. The
/// relation kind is read out of the key because a `Fact` carries no relation record
/// yet (RFC-002 §8.3's record is IR-5).
fn tag(fact: &Fact) -> String {
    match fact.class {
        FactClass::Relation => fact
            .subject_key
            .strip_prefix("rel:")
            .and_then(|rest| rest.split(':').next())
            .unwrap_or("relation")
            .to_string(),
        FactClass::Entity => "entity".to_string(),
        FactClass::Symbol => "symbol".to_string(),
        FactClass::Attribute => "attribute".to_string(),
        FactClass::Declaration => "declaration".to_string(),
        FactClass::Resolution => "resolution".to_string(),
    }
}

/// The kind a symbol fact declares, rendered beside its subject key so a golden pins
/// what the frontend says was declared (§8.2).
fn render_kind(fact: &Fact) -> String {
    match fact.symbol_kind {
        Some(kind) => format!(" kind={}", kind.canonical_token()),
        None => String::new(),
    }
}

fn render_status(status: &ParseStatus) -> String {
    let ranges = |ranges: &[architecture_application::ports::ByteRange]| {
        ranges
            .iter()
            .map(|range| format!("{}..{}", range.start, range.end))
            .collect::<Vec<_>>()
            .join(",")
    };
    match status {
        ParseStatus::Complete => "complete".to_string(),
        ParseStatus::Partial { ranges: unread } => format!("partial {}", ranges(unread)),
        ParseStatus::Failed { ranges: unread } => format!("failed {}", ranges(unread)),
    }
}

/// The golden rendering: a header naming the fixture, the parse record, then one line
/// per fact in `(tag, subject key)` order with its attributes.
fn render(relative: &str, module_path: &str, packages: &[&str]) -> String {
    let (_, parse, facts) = extract(relative, module_path, packages);
    let mut lines = vec![
        format!(
            "# {relative} | {module_path} | packages: {}",
            if packages.is_empty() {
                "-".to_string()
            } else {
                packages.join(",")
            }
        ),
        format!(
            "parse: {} | {} {}",
            render_status(&parse.status),
            parse.producer.id(),
            parse.producer.version()
        ),
    ];

    let mut rendered: Vec<(String, String)> = facts
        .iter()
        .map(|fact| {
            let mut line = format!("{} {}{}", tag(fact), fact.subject_key, render_kind(fact));
            for (key, value) in fact.attributes.iter() {
                line.push(' ');
                line.push_str(&format!("{key}={}", render_value(value)));
            }
            (tag(fact), line)
        })
        .collect();
    rendered.sort();
    lines.extend(rendered.into_iter().map(|(_, line)| line));
    lines.join("\n") + "\n"
}

fn expected(relative: &str) -> String {
    read(relative)
}

/// The whole emission of one fixture, pinned line by line. Every construct of RFC-003
/// §8.3's table appears in it, so a change in what any of them emits changes this file.
#[test]
fn constructs_emit_the_golden_facts() {
    assert_eq!(
        render("constructs.rs", "app::constructs", &["serde", "serde_json"]),
        expected("constructs.expected.txt")
    );
}

/// RFC-003 §8.2's kind set per construct, one fixture per row: the same frontend, the
/// smallest input that produces the construct, and the set of tags it must emit.
#[test]
fn every_construct_emits_its_kind_set() {
    let cases: &[(&str, &str, &[&str])] = &[
        ("mod_item", "kinds/mod_item.rs", &["contains", "entity"]),
        (
            "function_item",
            "kinds/function_item.rs",
            &["declares", "entity", "symbol"],
        ),
        (
            "struct_item",
            "kinds/struct_item.rs",
            &["declares", "entity", "symbol"],
        ),
        (
            "trait_item",
            "kinds/trait_item.rs",
            &["declares", "entity", "symbol"],
        ),
        (
            "const_item",
            "kinds/const_item.rs",
            &["declares", "entity", "symbol"],
        ),
        (
            "field_declaration",
            "kinds/field_declaration.rs",
            &["declares", "entity", "symbol"],
        ),
        (
            "impl_item with trait",
            "kinds/impl_item_trait.rs",
            &["declares", "entity", "implements", "symbol"],
        ),
        (
            "impl_item inherent",
            "kinds/impl_item_inherent.rs",
            &["declares", "entity", "symbol"],
        ),
        (
            "use_declaration naming a package",
            "kinds/use_package.rs",
            &["entity", "imports"],
        ),
        (
            "use_declaration naming nothing",
            "kinds/use_unresolved.rs",
            &["attribute", "entity"],
        ),
        (
            "call_expression (Calls gated on RFC-004)",
            "kinds/call_expression.rs",
            &["attribute", "declares", "entity", "symbol"],
        ),
        (
            "struct_expression (Creates gated on RFC-004)",
            "kinds/struct_expression.rs",
            &["attribute", "declares", "entity", "symbol"],
        ),
    ];

    for (construct, fixture, expected) in cases {
        let module_path = format!(
            "kinds::{}",
            fixture.trim_start_matches("kinds/").trim_end_matches(".rs")
        );
        let (_, _, facts) = extract(fixture, &module_path, &["serde"]);
        let mut emitted: Vec<String> = facts.iter().map(tag).collect();
        emitted.sort();
        emitted.dedup();
        assert_eq!(emitted, *expected, "{construct} ({fixture})");
    }
}

/// The symbol kind is the construct's (§8.2), one fixture per construct: the smallest
/// input that produces it and the kinds it must declare. `impl` methods keep their
/// container — the type — so their kind is `function`, not a distinct kind of their
/// own (RFC-003 §8.3).
#[test]
fn every_construct_emits_the_symbol_kind_of_its_construct() {
    let cases: &[(&str, &[&str])] = &[
        ("kinds/mod_item.rs", &[]),
        ("kinds/function_item.rs", &["function"]),
        ("kinds/struct_item.rs", &["struct"]),
        ("kinds/trait_item.rs", &["trait"]),
        ("kinds/const_item.rs", &["const"]),
        ("kinds/field_declaration.rs", &["field", "struct"]),
        ("kinds/impl_item_trait.rs", &["struct", "trait"]),
        ("kinds/impl_item_inherent.rs", &["function", "struct"]),
        ("kinds/use_package.rs", &[]),
        ("kinds/use_unresolved.rs", &[]),
        ("kinds/call_expression.rs", &["function"]),
        ("kinds/struct_expression.rs", &["function"]),
    ];

    for (fixture, expected) in cases {
        let module_path = format!(
            "kinds::{}",
            fixture.trim_start_matches("kinds/").trim_end_matches(".rs")
        );
        let (_, _, facts) = extract(fixture, &module_path, &["serde"]);
        let mut emitted: Vec<&str> = facts
            .iter()
            .filter_map(|fact| fact.symbol_kind)
            .map(|kind| kind.canonical_token())
            .collect();
        emitted.sort_unstable();
        assert_eq!(emitted, *expected, "{fixture}");
    }
}

/// A `Symbol` fact says what its construct declares and every other class carries no
/// kind at all (RFC-002 §8.2). The whole-emission fixture also pins that the frontend
/// reaches every kind it can express.
#[test]
fn only_a_symbol_fact_carries_a_symbol_kind() {
    let (_, _, facts) = extract("constructs.rs", "app::constructs", &["serde", "serde_json"]);

    for fact in &facts {
        assert_eq!(
            fact.class == FactClass::Symbol,
            fact.symbol_kind.is_some(),
            "{} carries {:?}",
            fact.subject_key,
            fact.symbol_kind
        );
    }

    let mut kinds: Vec<&str> = facts
        .iter()
        .filter_map(|fact| fact.symbol_kind)
        .map(|kind| kind.canonical_token())
        .collect();
    kinds.sort_unstable();
    kinds.dedup();
    assert_eq!(kinds, vec!["const", "field", "function", "struct", "trait"]);
}

/// §8.7's `FactId` inputs are the class, the scope key and the subject key, so a
/// declaration's kind has to be in its subject key: otherwise a `struct Point` and a
/// `fn Point` of one module are one subject, and recording them unions two assertions
/// into one fact. Two facts, two ids, two kinds, no merge.
#[test]
fn a_struct_and_a_function_of_one_name_are_two_facts() {
    let (_, _, facts) = extract("same_name.rs", "app::same_name", &[]);
    let mut set = FactSet::new(FactScope {
        workspace: "/workspace".to_string(),
        snapshot: Digest::from_bytes([0x11; 32]),
    });
    let emitted = facts.len();
    for fact in facts {
        let id = fact.id(&set.scope.workspace);
        set.insert(id, fact).expect("a frontend fact is insertable");
    }

    assert_eq!(set.len(), emitted, "no two declarations share an id");

    let mut points: Vec<(&str, &str)> = set
        .iter()
        .filter(|(_, fact)| {
            fact.class == FactClass::Symbol && fact.subject_key.ends_with("::Point")
        })
        .map(|(_, fact)| {
            (
                fact.subject_key.as_str(),
                fact.symbol_kind
                    .expect("a symbol fact carries a kind")
                    .canonical_token(),
            )
        })
        .collect();
    points.sort_unstable();

    assert_eq!(points.len(), 2, "{points:?}");
    assert_ne!(points[0].0, points[1].0);
    let mut kinds = [points[0].1, points[1].1];
    kinds.sort_unstable();
    assert_eq!(kinds, ["function", "struct"]);
}

/// A file that does not parse still produces the facts of what did, and says so with
/// byte ranges (RFC-003 §8.7).
#[test]
fn malformed_file_is_partial_and_keeps_well_formed_facts() {
    assert_eq!(
        render("malformed.rs", "app::malformed", &[]),
        expected("malformed.expected.txt")
    );

    let (_, parse, facts) = extract("malformed.rs", "app::malformed", &[]);
    let ParseStatus::Partial { ranges } = &parse.status else {
        panic!("a malformed file is partial, not {:?}", parse.status);
    };
    assert!(!ranges.is_empty());
    assert!(
        facts
            .iter()
            .any(|fact| fact.class == FactClass::Symbol && fact.subject_key.ends_with("::first")),
        "the well-formed items before the damage keep their facts"
    );
}

/// The same bytes and the same keys produce the same facts twice: the suite passing
/// twice unchanged is what determinism means here, and this pins it without the run.
#[test]
fn extraction_is_deterministic() {
    let first = render("constructs.rs", "app::constructs", &["serde", "serde_json"]);
    let second = render("constructs.rs", "app::constructs", &["serde", "serde_json"]);
    assert_eq!(first, second);
}

/// An unresolved end is never a relation (RFC-003 §8.5): every relation names a target
/// that is a package coordinate, and every other reference is an attribute.
#[test]
fn unresolved_references_are_attributes_and_never_relations() {
    let (_, _, facts) = extract("constructs.rs", "app::constructs", &["serde", "serde_json"]);

    for fact in facts
        .iter()
        .filter(|fact| fact.class == FactClass::Relation)
    {
        assert!(
            fact.subject_key.starts_with("rel:"),
            "a relation is keyed by kind and both ends: {}",
            fact.subject_key
        );
        if fact.subject_key.contains("rel:imports:") {
            assert!(
                fact.subject_key.contains("|package:serde"),
                "an import names a declared package: {}",
                fact.subject_key
            );
        }
    }

    let unresolved: Vec<&str> = facts
        .iter()
        .filter(|fact| fact.attributes.get("rust:unresolved_reference").is_some())
        .map(|fact| fact.subject_key.as_str())
        .collect();
    assert_eq!(
        unresolved,
        vec!["app::constructs", "symbol:function:app::constructs::build"]
    );
}

/// The frontend the fixture was read with reports the id and version the snapshot's
/// adapter axis stores, and the parse record names the same producer (RFC-003 §8.6).
#[test]
fn parse_record_names_the_frontend_that_read_the_file() {
    let (frontend, parse, _) =
        extract("constructs.rs", "app::constructs", &["serde", "serde_json"]);
    assert_eq!(parse.producer.id(), frontend.id());
    assert_eq!(parse.producer.version(), frontend.version());
    assert_eq!(parse.producer.id(), "rust-frontend");
    assert_eq!(parse.producer.version(), "0.2.0");
}
