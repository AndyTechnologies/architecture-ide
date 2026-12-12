//! The TypeScript frontend against fixtures on disk: golden facts, the emitted kind set
//! per construct, the partial-parse path, and the neutrality proof RFC-003 §8.9 and
//! RFC-002 §11's IR-8 ask for (RFC-003 §8.3, §8.7).

use architecture_application::ports::{
    ByteRange, LanguageFrontend, ParseRecord, ParseStatus, ScopeKeys, SourceInput,
};
use architecture_infrastructure::language::rust::RustFrontend;
use architecture_infrastructure::language::typescript::TypeScriptFrontend;
use architecture_ir::attribute::AttributeValue;
use architecture_ir::fact::{Fact, FactClass, FactScope, FactSet};
use architecture_ir::identity::Digest;
use std::path::{Path, PathBuf};

fn fixtures(language: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(language)
}

fn read(language: &str, relative: &str) -> String {
    let path = fixtures(language).join(relative);
    std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))
        .unwrap()
}

fn keys(module_path: &str, extension: &str, packages: &[&str]) -> ScopeKeys {
    ScopeKeys {
        scope_key: module_path.replace("::", "/") + extension,
        module_path: module_path.to_string(),
        packages: packages
            .iter()
            .map(|package| (*package).to_string())
            .collect(),
    }
}

/// Extract one fixture with the production frontend of its language.
fn extract(
    language: &str,
    relative: &str,
    module_path: &str,
    packages: &[&str],
) -> (String, ParseRecord, Vec<Fact>) {
    let extension = if language == "rust" { ".rs" } else { ".ts" };
    let content = read(language, relative);
    let scope = keys(module_path, extension, packages);
    let source = SourceInput {
        path: &scope.scope_key,
        content: &content,
    };
    let extracted = match language {
        "rust" => RustFrontend::new().extract(source, &scope),
        _ => TypeScriptFrontend::new().extract(source, &scope),
    };
    (content, extracted.parse, extracted.facts)
}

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

/// The tag of a fact: its class, or the relation kind its canonical key names.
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
    let ranges = |ranges: &[ByteRange]| {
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
fn render(language: &str, relative: &str, module_path: &str, packages: &[&str]) -> String {
    let (_, parse, facts) = extract(language, relative, module_path, packages);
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

/// The whole emission of one file, pinned line by line, so a change in what any
/// construct emits changes this file.
#[test]
fn constructs_emit_the_golden_facts() {
    assert_eq!(
        render(
            "typescript",
            "constructs.ts",
            "app::constructs",
            &["serde", "serde_json"]
        ),
        read("typescript", "constructs.expected.txt")
    );
}

/// The emitted kind set per construct, one fixture per construct (RFC-003 §8.2, §8.3).
#[test]
fn every_construct_emits_its_kind_set() {
    let cases: &[(&str, &str, &[&str])] = &[
        (
            "export * from './x' (module composition)",
            "kinds/module_composition.ts",
            &["contains", "entity"],
        ),
        (
            "namespace (inline module)",
            "kinds/namespace.ts",
            &["contains", "entity"],
        ),
        (
            "function_declaration",
            "kinds/function_declaration.ts",
            &["declares", "entity", "symbol"],
        ),
        (
            "class_declaration",
            "kinds/class_declaration.ts",
            &["declares", "entity", "symbol"],
        ),
        (
            "interface_declaration",
            "kinds/interface_declaration.ts",
            &["declares", "entity", "symbol"],
        ),
        (
            "const declaration",
            "kinds/const_declaration.ts",
            &["declares", "entity", "symbol"],
        ),
        (
            "interface property",
            "kinds/interface_property.ts",
            &["declares", "entity", "symbol"],
        ),
        (
            "class members (inherent)",
            "kinds/class_members.ts",
            &["declares", "entity", "symbol"],
        ),
        (
            "class implements",
            "kinds/class_implements.ts",
            &["declares", "entity", "implements", "symbol"],
        ),
        (
            "import naming a package",
            "kinds/import_package.ts",
            &["entity", "imports"],
        ),
        (
            "import type naming a package",
            "kinds/import_type_only.ts",
            &["entity", "imports"],
        ),
        (
            "import naming nothing",
            "kinds/import_unresolved.ts",
            &["attribute", "entity"],
        ),
        (
            "call_expression (Calls gated on RFC-004)",
            "kinds/call_expression.ts",
            &["attribute", "declares", "entity", "symbol"],
        ),
        (
            "new_expression (Creates gated on RFC-004)",
            "kinds/new_expression.ts",
            &["attribute", "declares", "entity", "symbol"],
        ),
    ];

    for (construct, fixture, expected) in cases {
        let module_path = format!(
            "kinds::{}",
            fixture.trim_start_matches("kinds/").trim_end_matches(".ts")
        );
        let (_, _, facts) = extract("typescript", fixture, &module_path, &["serde"]);
        let mut emitted: Vec<String> = facts.iter().map(tag).collect();
        emitted.sort();
        emitted.dedup();
        assert_eq!(emitted, *expected, "{construct} ({fixture})");
    }
}

/// The symbol kind is the construct's (§8.2, read through RFC-002 §8.10), one fixture
/// per construct. A class member is a `function` or a `field` and an interface member
/// is a `field`, because the member belongs to the type that declares it.
#[test]
fn every_construct_emits_the_symbol_kind_of_its_construct() {
    let cases: &[(&str, &[&str])] = &[
        ("kinds/module_composition.ts", &[]),
        ("kinds/namespace.ts", &[]),
        ("kinds/function_declaration.ts", &["function"]),
        ("kinds/class_declaration.ts", &["class"]),
        ("kinds/interface_declaration.ts", &["interface"]),
        ("kinds/const_declaration.ts", &["const"]),
        ("kinds/interface_property.ts", &["field", "interface"]),
        ("kinds/class_members.ts", &["class", "function"]),
        ("kinds/class_implements.ts", &["class", "interface"]),
        ("kinds/import_package.ts", &[]),
        ("kinds/import_type_only.ts", &[]),
        ("kinds/import_unresolved.ts", &[]),
        ("kinds/call_expression.ts", &["function"]),
        ("kinds/new_expression.ts", &["function"]),
    ];

    for (fixture, expected) in cases {
        let module_path = format!(
            "kinds::{}",
            fixture.trim_start_matches("kinds/").trim_end_matches(".ts")
        );
        let (_, _, facts) = extract("typescript", fixture, &module_path, &["serde"]);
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
/// kind at all (RFC-002 §8.2), across the whole-emission fixture.
#[test]
fn only_a_symbol_fact_carries_a_symbol_kind() {
    let (_, _, facts) = extract(
        "typescript",
        "constructs.ts",
        "app::constructs",
        &["serde", "serde_json"],
    );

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
    assert_eq!(
        kinds,
        vec!["class", "const", "field", "function", "interface"]
    );
}

/// `ts:type_only` is the attribute RFC-002 §8.10 gives the import row: it is on every
/// `Imports` relation and it says what the syntax says.
#[test]
fn imports_carry_the_type_only_attribute() {
    let type_only = |fixture: &str| -> bool {
        let (_, _, facts) = extract("typescript", fixture, "kinds::import", &["serde"]);
        let relation = facts
            .iter()
            .find(|fact| fact.subject_key.starts_with("rel:imports:"))
            .unwrap_or_else(|| panic!("{fixture} emits an Imports relation"));
        match relation.attributes.get("ts:type_only") {
            Some(AttributeValue::Bool(flag)) => *flag,
            other => panic!("{fixture} carries a boolean ts:type_only, not {other:?}"),
        }
    };

    assert!(type_only("kinds/import_type_only.ts"));
    assert!(!type_only("kinds/import_package.ts"));
}

/// §8.7's `FactId` inputs are the class, the scope key and the subject key, so a
/// declaration's kind has to be in its subject key: otherwise a `class Point` and a
/// `function Point` of one module are one subject, and recording them unions two
/// assertions into one fact. Two facts, two ids, two kinds, no merge.
#[test]
fn a_class_and_a_function_of_one_name_are_two_facts() {
    let (_, _, facts) = extract("typescript", "same_name.ts", "app::same_name", &[]);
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
    let mut kinds = [points[0].1, points[1].1];
    kinds.sort_unstable();
    assert_eq!(kinds, ["class", "function"]);
}

/// A file that does not parse still produces the facts of what did, and says so with
/// byte ranges (RFC-003 §8.7).
#[test]
fn malformed_file_is_partial_and_keeps_well_formed_facts() {
    assert_eq!(
        render("typescript", "malformed.ts", "app::malformed", &[]),
        read("typescript", "malformed.expected.txt")
    );

    let (_, parse, facts) = extract("typescript", "malformed.ts", "app::malformed", &[]);
    let ParseStatus::Partial { ranges } = &parse.status else {
        panic!("a malformed file is partial, not {:?}", parse.status);
    };
    assert!(!ranges.is_empty());
    for name in ["first", "last"] {
        assert!(
            facts
                .iter()
                .any(|fact| fact.class == FactClass::Symbol && fact.subject_key.ends_with(name)),
            "the well-formed items keep their facts: {name}"
        );
    }
}

/// An unresolved end is never a relation (RFC-003 §8.5).
#[test]
fn unresolved_references_are_attributes_and_never_relations() {
    let (_, _, facts) = extract(
        "typescript",
        "constructs.ts",
        "app::constructs",
        &["serde", "serde_json"],
    );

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
                fact.subject_key.contains("|package:"),
                "an import names a declared package: {}",
                fact.subject_key
            );
        }
    }

    let unresolved: Vec<&str> = facts
        .iter()
        .filter(|fact| fact.attributes.get("ts:unresolved_reference").is_some())
        .map(|fact| fact.subject_key.as_str())
        .collect();
    assert_eq!(
        unresolved,
        vec!["app::constructs", "symbol:function:app::constructs::build"]
    );

    let keys: Vec<&str> = facts
        .iter()
        .flat_map(|fact| fact.attributes.iter().map(|(key, _)| key.as_str()))
        .collect();
    assert!(
        keys.iter().all(|key| key.starts_with("ts:")),
        "one namespace per owner (RFC-003 §8.4): {keys:?}"
    );
}

/// The same bytes and the same keys produce the same facts twice.
#[test]
fn extraction_is_deterministic() {
    let first = render("typescript", "constructs.ts", "app::constructs", &["serde"]);
    let second = render("typescript", "constructs.ts", "app::constructs", &["serde"]);
    assert_eq!(first, second);
}

/// The parse record names the frontend that read the file and that the snapshot's
/// adapter axis stores (RFC-003 §8.6).
#[test]
fn parse_record_names_the_frontend_that_read_the_file() {
    let (_, parse, _) = extract("typescript", "constructs.ts", "app::constructs", &[]);
    let frontend = TypeScriptFrontend::new();
    assert_eq!(parse.producer.id(), frontend.id());
    assert_eq!(parse.producer.version(), frontend.version());
    assert_eq!(parse.producer.id(), "ts-frontend");
    assert_eq!(parse.producer.version(), "0.2.0");
}

/// RFC-002 §11's IR-8, the neutrality proof: for every construct both languages
/// express, one Rust fixture and one TypeScript fixture produce the **same emitted
/// kind set** through the same port. The facts, keys and attributes differ by
/// language; the kind set must not (RFC-002 §8.10, RFC-003 §8.9).
#[test]
fn rust_and_typescript_emit_the_same_kind_set_per_construct() {
    let cases: &[(&str, &str, &str, &[&str])] = &[
        (
            "module composition",
            "kinds/mod_item.rs",
            "kinds/module_composition.ts",
            &["contains", "entity"],
        ),
        (
            "inline module",
            "kinds/mod_item.rs",
            "kinds/namespace.ts",
            &["contains", "entity"],
        ),
        (
            "function",
            "kinds/function_item.rs",
            "kinds/function_declaration.ts",
            &["declares", "entity", "symbol"],
        ),
        (
            "named type",
            "kinds/struct_item.rs",
            "kinds/class_declaration.ts",
            &["declares", "entity", "symbol"],
        ),
        (
            "abstract type",
            "kinds/trait_item.rs",
            "kinds/interface_declaration.ts",
            &["declares", "entity", "symbol"],
        ),
        (
            "constant",
            "kinds/const_item.rs",
            "kinds/const_declaration.ts",
            &["declares", "entity", "symbol"],
        ),
        (
            "field",
            "kinds/field_declaration.rs",
            "kinds/interface_property.ts",
            &["declares", "entity", "symbol"],
        ),
        (
            "membership without a trait",
            "kinds/impl_item_inherent.rs",
            "kinds/class_members.ts",
            &["declares", "entity", "symbol"],
        ),
        (
            "implementation",
            "kinds/impl_item_trait.rs",
            "kinds/class_implements.ts",
            &["declares", "entity", "implements", "symbol"],
        ),
        (
            "import of a declared package",
            "kinds/use_package.rs",
            "kinds/import_package.ts",
            &["entity", "imports"],
        ),
        (
            "import of something unnamable",
            "kinds/use_unresolved.rs",
            "kinds/import_unresolved.ts",
            &["attribute", "entity"],
        ),
        (
            "call (Calls gated on RFC-004)",
            "kinds/call_expression.rs",
            "kinds/call_expression.ts",
            &["attribute", "declares", "entity", "symbol"],
        ),
        (
            "construction (Creates gated on RFC-004)",
            "kinds/struct_expression.rs",
            "kinds/new_expression.ts",
            &["attribute", "declares", "entity", "symbol"],
        ),
    ];

    for (construct, rust_fixture, typescript_fixture, expected) in cases {
        let module_path = "neutral::case";
        let kinds = |language: &str, fixture: &str| {
            let (_, _, facts) = extract(language, fixture, module_path, &["serde"]);
            let mut emitted: Vec<String> = facts.iter().map(tag).collect();
            emitted.sort();
            emitted.dedup();
            emitted
        };

        let rust = kinds("rust", rust_fixture);
        let typescript = kinds("typescript", typescript_fixture);

        assert_eq!(rust, *expected, "rust: {construct} ({rust_fixture})");
        assert_eq!(
            typescript, rust,
            "{construct}: {rust_fixture} vs {typescript_fixture}"
        );
    }
}

/// Both frontends publish the four ungated kinds and nothing else: a second language
/// is a second producer, not a wider contract (RFC-003 §8.2, §8.8).
#[test]
fn both_frontends_claim_the_same_capabilities() {
    let rust = RustFrontend::new();
    let typescript = TypeScriptFrontend::new();

    assert_eq!(
        typescript.descriptors()[0].capabilities,
        rust.descriptors()[0].capabilities
    );
    assert_eq!(typescript.descriptors()[0].language, "typescript");
    assert_eq!(
        typescript.descriptors()[0].extensions,
        vec!["ts".to_string()]
    );
    assert_eq!(typescript.id(), "ts-frontend");
    assert_eq!(typescript.version(), "0.2.0");
}
