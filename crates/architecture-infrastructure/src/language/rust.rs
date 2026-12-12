//! The Rust frontend: Tree-sitter's Rust grammar behind `ports::LanguageFrontend`.
//!
//! RFC-003 §8.1 fixes the engine (tree-sitter 0.27.2 with tree-sitter-rust 0.24.2) and
//! §8.2 fixes what this frontend may assert: `Contains`, `Declares`, `Implements` and
//! `Imports`, the four core kinds that need no resolution. `Calls` and `Creates` are
//! core and gated on RFC-004, and the seven deferred kinds are out of the core, so a
//! call or a struct expression is recorded as an unresolved reference (§8.3, §8.5) and
//! never as a relation.
//!
//! # Canonical keys this frontend emits
//!
//! `scope_key` is the workspace-relative path on every fact (§8.3). `subject_key` is a
//! canonical key from these four shapes, and nothing else:
//!
//! ```text
//! <module key>     a module path, e.g. "app::parse"
//! <symbol key>     "symbol:<kind token>:<container key>::<declared name>" — the kind is
//!                  part of what the declaration is, so it is part of its identity
//! <package key>    "package:<declared dependency name>"
//! <relation key>   "rel:<kind token>:<source key>|<target key>"
//! ```
//!
//! A relation end that names a declaration this frontend just emitted is that symbol's
//! key; an end it cannot resolve — an `impl`'s type and trait — stays a
//! `<module key>::<name>` path (RFC-003 §8.5). A `Declares` end therefore distinguishes
//! two declarations of one name.
//!
//! The relation key names both ends because a [`Fact`] carries no relation record yet:
//! RFC-002 §8.3's record (`source: FactId, target: FactId, kind`) is IR-5 and does not
//! exist, and RFC-003 §8.8 forbids this frontend from deriving or choosing a `FactId`.
//! The pipeline reads the two ends out of the key; when IR-5 lands, the record replaces
//! the key and the pipeline stops splitting a string.

use architecture_application::ports::{
    ByteRange, Extracted, LanguageDescriptor, LanguageFrontend, ParseRecord, ParseStatus,
    ScopeKeys, SourceInput,
};
use architecture_ir::attribute::{AttributeMap, AttributeValue};
use architecture_ir::evidence::{Evidence, EvidenceKind, EvidenceLocation, Producer};
use architecture_ir::fact::{Fact, FactClass, FactMode};
use architecture_ir::identity::Digest;
use architecture_ir::relation::RelationKind;
use architecture_ir::symbol::SymbolKind;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::{Node, Parser, Tree};

/// Producer id of this frontend: what each evidence record carries and what the
/// snapshot's adapter axis stores (RFC-002 §8.4, RFC-003 §8.6).
pub const ID: &str = "rust-frontend";

/// Producer version (RFC-003 §8.6). It changes when what this frontend *emits* can
/// change — the grammar version, the wrapper vocabulary, the extractor logic, the
/// symbol kind set or the attribute key set — and never for a build timestamp, a commit
/// hash or a dirty tree.
pub const VERSION: &str = "0.2.0";

/// The language name this frontend answers to.
pub const LANGUAGE: &str = "rust";

/// The file extensions this frontend reads, without the dot.
pub const EXTENSIONS: &[&str] = &["rs"];

/// The four core kinds this frontend can prove (RFC-003 §8.2). `Calls` and `Creates`
/// are core and gated on RFC-004, so they are not claimed here.
pub const CAPABILITIES: &[RelationKind] = &[
    RelationKind::Contains,
    RelationKind::Declares,
    RelationKind::Implements,
    RelationKind::Imports,
];

/// The attribute keys this frontend emits (RFC-003 §8.4's closed set).
const KEY_INLINE_MODULE: &str = "rust:inline_module";
const KEY_GLOB: &str = "rust:glob";
const KEY_UNRESOLVED_REFERENCE: &str = "rust:unresolved_reference";

/// Tags that keep the two canonical key spaces apart.
const RELATION_TAG: &str = "rel:";
const PACKAGE_TAG: &str = "package:";
const SYMBOL_TAG: &str = "symbol:";

/// The Rust frontend.
#[derive(Debug, Clone)]
pub struct RustFrontend {
    descriptors: Vec<LanguageDescriptor>,
}

impl RustFrontend {
    /// Build the frontend with the descriptor it publishes to the pipeline.
    #[must_use]
    pub fn new() -> Self {
        Self {
            descriptors: vec![LanguageDescriptor {
                extensions: EXTENSIONS
                    .iter()
                    .map(|extension| (*extension).to_string())
                    .collect(),
                language: LANGUAGE.to_string(),
                capabilities: CAPABILITIES.to_vec(),
            }],
        }
    }

    /// Parse `content`, or `None` when the grammar cannot be loaded or the parse is
    /// cancelled.
    fn parse(content: &str) -> Option<Tree> {
        let mut parser = Parser::new();
        parser
            .set_language(&tree_sitter_rust::LANGUAGE.into())
            .ok()?;
        parser.parse(content, None)
    }
}

impl Default for RustFrontend {
    fn default() -> Self {
        Self::new()
    }
}

impl LanguageFrontend for RustFrontend {
    fn id(&self) -> &str {
        ID
    }

    fn version(&self) -> &str {
        VERSION
    }

    fn descriptors(&self) -> &[LanguageDescriptor] {
        &self.descriptors
    }

    fn extract(&self, source: SourceInput<'_>, keys: &ScopeKeys) -> Extracted {
        let producer = Producer::new(ID, VERSION).expect("a frontend id and version are set");
        let Some(tree) = Self::parse(source.content) else {
            return Extracted {
                facts: Vec::new(),
                parse: ParseRecord {
                    status: ParseStatus::Failed {
                        ranges: whole_file(source.content),
                    },
                    producer,
                },
            };
        };

        let root = tree.root_node();
        let mut extraction = Extraction {
            keys,
            content: source.content,
            producer,
            content_hash: Digest::from_bytes(*blake3::hash(source.content.as_bytes()).as_bytes()),
            facts: Vec::new(),
            unresolved: BTreeMap::new(),
            unreadable: Vec::new(),
        };

        if root.has_error() {
            extraction.collect_unreadable(root);
            extraction.unreadable.sort();
            extraction.unreadable.dedup();
        }
        // RFC-003 §8.3: the file is a module, and that module is the root of the tree.
        extraction.emit_entity(&keys.module_path, root, AttributeMap::new());
        extraction.walk_module(root, &keys.module_path);
        extraction.emit_unresolved();

        let read_everything = extraction.unreadable.is_empty();
        let status = match (extraction.facts.is_empty(), read_everything) {
            (_, true) => ParseStatus::Complete,
            (false, false) => ParseStatus::Partial {
                ranges: extraction.unreadable,
            },
            (true, false) => ParseStatus::Failed {
                ranges: extraction.unreadable,
            },
        };
        Extracted {
            facts: extraction.facts,
            parse: ParseRecord {
                status,
                producer: extraction.producer,
            },
        }
    }
}

/// The byte range of the whole file, for the case where the grammar refuses the input.
fn whole_file(content: &str) -> Vec<ByteRange> {
    ByteRange::new(0, u32::try_from(content.len()).unwrap_or(u32::MAX))
        .map(|range| vec![range])
        .unwrap_or_default()
}

/// The grammar node kinds this frontend reads, named once so no extractor holds a
/// node-kind string (RFC-003 §8.1, cost 2). The table is pinned against the grammar's
/// own `node-types.json` by a test.
const NODE_KINDS: &[(Kind, &str)] = &[
    (Kind::ModItem, "mod_item"),
    (Kind::FunctionItem, "function_item"),
    (Kind::StructItem, "struct_item"),
    (Kind::TraitItem, "trait_item"),
    (Kind::ConstItem, "const_item"),
    (Kind::FieldDeclaration, "field_declaration"),
    (Kind::ImplItem, "impl_item"),
    (Kind::UseDeclaration, "use_declaration"),
    (Kind::CallExpression, "call_expression"),
    (Kind::StructExpression, "struct_expression"),
];

/// One node kind this frontend reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    ModItem,
    FunctionItem,
    StructItem,
    TraitItem,
    ConstItem,
    FieldDeclaration,
    ImplItem,
    UseDeclaration,
    CallExpression,
    StructExpression,
}

impl Kind {
    /// The kind a node is, or `None` when this frontend does not read it.
    fn of(node: &Node<'_>) -> Option<Self> {
        let kind = node.kind();
        NODE_KINDS
            .iter()
            .find(|(_, token)| *token == kind)
            .map(|(kind, _)| *kind)
    }

    /// The grammar token of this kind.
    fn token(self) -> &'static str {
        NODE_KINDS
            .iter()
            .find(|(kind, _)| *kind == self)
            .map(|(_, token)| *token)
            .expect("every kind has a token")
    }

    /// The symbol kind a declaration of this construct asserts (RFC-002 §8.2). A
    /// method is a `Function` whose container is the type, so the grammar's
    /// `function_item` answers the same at module level and inside an `impl`.
    fn symbol_kind(self) -> Option<SymbolKind> {
        match self {
            Self::FunctionItem => Some(SymbolKind::Function),
            Self::StructItem => Some(SymbolKind::Struct),
            Self::TraitItem => Some(SymbolKind::Trait),
            Self::ConstItem => Some(SymbolKind::Const),
            Self::FieldDeclaration => Some(SymbolKind::Field),
            Self::ModItem
            | Self::ImplItem
            | Self::UseDeclaration
            | Self::CallExpression
            | Self::StructExpression => None,
        }
    }
}

/// One referrer's collected unresolved references: the evidence of the referring
/// declaration and the `(spelling, construct)` pairs it contains, both as sets so the
/// attribute value is sorted and deduplicated (RFC-003 §8.5).
type Unresolved = BTreeMap<String, (BTreeSet<Evidence>, BTreeSet<(String, String)>)>;

/// One extraction in progress: the facts emitted so far, the unresolved references and
/// the byte ranges that could not be read.
struct Extraction<'a> {
    keys: &'a ScopeKeys,
    content: &'a str,
    producer: Producer,
    content_hash: Digest,
    facts: Vec<Fact>,
    /// Referring key → its evidence and the `(spelling, construct)` pairs it collected.
    unresolved: Unresolved,
    unreadable: Vec<ByteRange>,
}

impl Extraction<'_> {
    /// Walk a module body: one item at a time, in tree order.
    fn walk_module(&mut self, body: Node<'_>, module_key: &str) {
        for index in 0..body.named_child_count() {
            let Some(item) = body.named_child(index as u32) else {
                continue;
            };
            self.walk_item(item, module_key);
        }
    }

    /// One item of a module body (RFC-003 §8.3's construct table).
    fn walk_item(&mut self, item: Node<'_>, module_key: &str) {
        let Some(kind) = Kind::of(&item) else {
            return;
        };
        match kind {
            Kind::ModItem => self.walk_mod_item(item, module_key),
            Kind::FunctionItem | Kind::StructItem | Kind::TraitItem | Kind::ConstItem => {
                let symbol_kind = kind
                    .symbol_kind()
                    .expect("a declaration construct carries a symbol kind");
                self.walk_declaration(item, module_key, symbol_kind);
                if kind == Kind::StructItem {
                    self.walk_fields(item, module_key);
                }
            }
            Kind::ImplItem => self.walk_impl_item(item, module_key),
            Kind::UseDeclaration => self.walk_use_declaration(item, module_key),
            Kind::FieldDeclaration | Kind::CallExpression | Kind::StructExpression => {}
        }
    }

    /// `mod x { … }` and `mod x;`: the module entity, the `Contains` from its container
    /// and, when the body is here, its own items.
    fn walk_mod_item(&mut self, item: Node<'_>, module_key: &str) {
        let Some(name) = self.field_text(item, "name") else {
            return;
        };
        let module = join(module_key, name);
        let body = item.child_by_field_name("body");
        let mut attributes = AttributeMap::new();
        attributes.insert(KEY_INLINE_MODULE, AttributeValue::Bool(body.is_some()));
        self.emit_entity(&module, item, attributes);
        self.emit_relation(
            RelationKind::Contains,
            module_key,
            &module,
            item,
            AttributeMap::new(),
        );
        if let Some(body) = body {
            self.walk_module(body, &module);
        }
    }

    /// A declaration inside a module: its symbol fact and the `Declares` from the
    /// module, plus every unresolved reference its own text contains.
    fn walk_declaration(&mut self, item: Node<'_>, container_key: &str, kind: SymbolKind) {
        let Some(name) = self.field_text(item, "name") else {
            return;
        };
        let symbol = symbol_key(kind, container_key, name);
        self.emit_symbol(&symbol, kind, item);
        self.emit_relation(
            RelationKind::Declares,
            container_key,
            &symbol,
            item,
            AttributeMap::new(),
        );
        self.collect_unresolved(item, &symbol);
    }

    /// `field_declaration` inside a struct: a symbol whose container is the struct.
    fn walk_fields(&mut self, item: Node<'_>, module_key: &str) {
        let Some(struct_name) = self.field_text(item, "name") else {
            return;
        };
        let owner = symbol_key(SymbolKind::Struct, module_key, struct_name);
        let Some(body) = item.child_by_field_name("body") else {
            return;
        };
        for index in 0..body.named_child_count() {
            let Some(field) = body.named_child(index as u32) else {
                continue;
            };
            if Kind::of(&field) != Some(Kind::FieldDeclaration) {
                continue;
            }
            let Some(name) = self.field_text(field, "name") else {
                continue;
            };
            let symbol = symbol_key(SymbolKind::Field, &owner, name);
            self.emit_symbol(&symbol, SymbolKind::Field, field);
            self.emit_relation(
                RelationKind::Declares,
                &owner,
                &symbol,
                field,
                AttributeMap::new(),
            );
        }
    }

    /// `impl Trait for Type`: the `Implements` relation, and the methods of the body,
    /// which belong to the type (RFC-003 §8.3).
    fn walk_impl_item(&mut self, item: Node<'_>, module_key: &str) {
        let Some(type_node) = item.child_by_field_name("type") else {
            return;
        };
        let owner = join(module_key, declared_name(self.text(type_node)));
        if let Some(trait_node) = item.child_by_field_name("trait") {
            let implemented = join(module_key, declared_name(self.text(trait_node)));
            self.emit_relation(
                RelationKind::Implements,
                &owner,
                &implemented,
                item,
                AttributeMap::new(),
            );
        }
        let Some(body) = item.child_by_field_name("body") else {
            return;
        };
        for index in 0..body.named_child_count() {
            let Some(method) = body.named_child(index as u32) else {
                continue;
            };
            if Kind::of(&method) != Some(Kind::FunctionItem) {
                continue;
            }
            self.walk_declaration(method, &owner, SymbolKind::Function);
        }
    }

    /// `use …`: an `Imports` when the first segment names a declared dependency package,
    /// the unresolved-reference attribute when it does not (RFC-003 §8.3, §8.5).
    fn walk_use_declaration(&mut self, item: Node<'_>, module_key: &str) {
        let Some(argument) = item.child_by_field_name("argument") else {
            return;
        };
        let text = self.text(argument).trim().to_string();
        let mut attributes = AttributeMap::new();
        attributes.insert(KEY_GLOB, AttributeValue::Bool(is_glob(&text)));
        match declared_package(self.keys.packages.as_slice(), &text).map(str::to_string) {
            Some(package) => {
                let target = format!("{PACKAGE_TAG}{package}");
                self.emit_relation(RelationKind::Imports, module_key, &target, item, attributes);
            }
            None => self.add_unresolved(module_key, &text, "use_declaration", item),
        }
    }

    /// Record an unresolved reference on the declaration that contains it (RFC-003
    /// §8.5: one attribute fact per referring declaration, its value a sorted list).
    fn add_unresolved(&mut self, referrer: &str, spelling: &str, construct: &str, node: Node<'_>) {
        let evidence = self.evidence(node);
        self.unresolved
            .entry(referrer.to_string())
            .or_insert_with(|| (evidence, BTreeSet::new()))
            .1
            .insert((spelling.to_string(), construct.to_string()));
    }

    /// Collect every unresolved reference a declaration's own text contains: a call is
    /// not a `Calls` and a struct expression is not a `Creates` until RFC-004 can name
    /// the far end (RFC-003 §8.2, §8.3).
    fn collect_unresolved(&mut self, node: Node<'_>, referrer: &str) {
        if let Some(kind) = Kind::of(&node) {
            let field = match kind {
                Kind::CallExpression => Some("function"),
                Kind::StructExpression => Some("name"),
                _ => None,
            };
            if let Some(field) = field
                && let Some(target) = node.child_by_field_name(field)
            {
                let spelling = self.text(target).trim().to_string();
                self.add_unresolved(referrer, &spelling, kind.token(), node);
            }
        }
        for index in 0..node.named_child_count() {
            if let Some(child) = node.named_child(index as u32) {
                self.collect_unresolved(child, referrer);
            }
        }
    }

    /// The byte ranges of the error and missing nodes: what the parse did not
    /// understand, sorted and deduplicated so two runs encode the same record.
    fn collect_unreadable(&mut self, node: Node<'_>) {
        if node.is_error() || node.is_missing() {
            if let Some(range) = ByteRange::new(node.start_byte() as u32, node.end_byte() as u32) {
                self.unreadable.push(range);
            }
            return;
        }
        for index in 0..node.named_child_count() {
            if let Some(child) = node.named_child(index as u32) {
                self.collect_unreadable(child);
            }
        }
    }

    /// Emit every collected unresolved-reference attribute, one fact per referrer, in
    /// referrer key order.
    fn emit_unresolved(&mut self) {
        for (referrer, (evidence, entries)) in std::mem::take(&mut self.unresolved) {
            let list = entries
                .into_iter()
                .map(|(spelling, construct)| {
                    let mut nested = AttributeMap::new();
                    nested.insert("construct", AttributeValue::Str(construct));
                    nested.insert("spelling", AttributeValue::Str(spelling));
                    AttributeValue::Nested(nested)
                })
                .collect();
            let mut attributes = AttributeMap::new();
            attributes.insert(KEY_UNRESOLVED_REFERENCE, AttributeValue::List(list));
            self.push_fact(FactClass::Attribute, referrer, attributes, evidence);
        }
    }

    fn emit_entity(&mut self, key: &str, node: Node<'_>, attributes: AttributeMap) {
        let evidence = self.evidence(node);
        self.push_fact(FactClass::Entity, key.to_string(), attributes, evidence);
    }

    fn emit_symbol(&mut self, key: &str, kind: SymbolKind, node: Node<'_>) {
        let evidence = self.evidence(node);
        self.facts.push(
            Fact::new_symbol(
                kind,
                self.keys.scope_key.clone(),
                key.to_string(),
                FactMode::Extracted,
                AttributeMap::new(),
                evidence,
            )
            .expect("a frontend symbol fact carries its kind and evidence"),
        );
    }

    fn emit_relation(
        &mut self,
        kind: RelationKind,
        source: &str,
        target: &str,
        node: Node<'_>,
        attributes: AttributeMap,
    ) {
        let evidence = self.evidence(node);
        self.push_fact(
            FactClass::Relation,
            relation_key(kind, source, target),
            attributes,
            evidence,
        );
    }

    fn push_fact(
        &mut self,
        class: FactClass,
        subject_key: String,
        attributes: AttributeMap,
        evidence: BTreeSet<Evidence>,
    ) {
        self.facts.push(
            Fact::new(
                class,
                self.keys.scope_key.clone(),
                subject_key,
                FactMode::Extracted,
                attributes,
                evidence,
            )
            .expect("a frontend fact carries evidence"),
        );
    }

    fn evidence(&self, node: Node<'_>) -> BTreeSet<Evidence> {
        let start = node.start_position();
        let end = node.end_position();
        let location = EvidenceLocation::new(
            self.keys.scope_key.clone(),
            start.row as u32,
            start.column as u32,
            end.row as u32,
            end.column as u32,
        )
        .expect("a workspace-relative path and an ordered range are valid evidence");
        BTreeSet::from([Evidence::new(
            EvidenceKind::Syntax,
            location,
            self.producer.clone(),
            FactMode::Extracted,
            self.content_hash,
            None,
            BTreeSet::new(),
        )
        .expect("extracted syntax evidence carries no rule and no inputs")])
    }

    fn field_text(&self, node: Node<'_>, field: &str) -> Option<&str> {
        node.child_by_field_name(field)
            .map(|child| self.text(child))
    }

    fn text(&self, node: Node<'_>) -> &str {
        node.utf8_text(self.content.as_bytes()).unwrap_or("")
    }
}

/// Join a container key and a declared name into one canonical key.
fn join(container: &str, name: &str) -> String {
    format!("{container}::{name}")
}

/// The canonical key of a symbol fact: its kind, its container and its declared name.
fn symbol_key(kind: SymbolKind, container: &str, name: &str) -> String {
    format!("{SYMBOL_TAG}{}:{container}::{name}", kind.canonical_token())
}

/// The declared dependency package a `use` path starts with, if any. A crate is
/// imported under the hyphens of its manifest name written as underscores, so both
/// spellings of the same package match.
fn declared_package<'a>(packages: &'a [String], text: &str) -> Option<&'a str> {
    let first = text.split("::").next()?.trim().trim_start_matches('{');
    packages
        .iter()
        .find(|package| package.as_str() == first || package.replace('-', "_") == first)
        .map(String::as_str)
}

/// The canonical key of a relation: its kind and both ends.
fn relation_key(kind: RelationKind, source: &str, target: &str) -> String {
    format!("{RELATION_TAG}{}:{source}|{target}", kind.canonical_token())
}

/// The declared name of a type, trait or path: after the last separator, before any
/// generic arguments. RFC-004 owns what the path means; this only refuses to key a
/// symbol on punctuation.
fn declared_name(text: &str) -> &str {
    let name = text.trim();
    let name = name.rsplit("::").next().unwrap_or(name);
    name.split('<').next().unwrap_or(name).trim()
}

/// Whether a `use` argument imports a glob.
fn is_glob(text: &str) -> bool {
    text == "*" || text.ends_with("::*") || text.ends_with("::{*}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The wrapper vocabulary is the grammar's own inventory: a grammar bump that
    /// renames or drops a node kind fails here instead of silently extracting less
    /// (RFC-003 §8.1 cost 2, NFR-LF-003).
    #[test]
    fn node_kind_vocabulary_is_the_grammars_inventory() {
        let inventory: serde_json::Value =
            serde_json::from_str(tree_sitter_rust::NODE_TYPES).expect("the grammar ships JSON");
        let named: BTreeSet<&str> = inventory
            .as_array()
            .expect("node-types.json is a list")
            .iter()
            .filter_map(|entry| entry.get("type").and_then(|value| value.as_str()))
            .collect();

        for (_, token) in NODE_KINDS {
            assert!(named.contains(token), "{token} is not in node-types.json");
        }
    }

    /// Every kind resolves both ways, so the table is the only place a token is
    /// written.
    #[test]
    fn node_kinds_round_trip_through_the_table() {
        for (kind, token) in NODE_KINDS {
            assert_eq!(kind.token(), *token);
        }
    }

    #[test]
    fn declared_names_drop_paths_and_generics() {
        assert_eq!(declared_name("Point"), "Point");
        assert_eq!(declared_name("a::b::Point"), "Point");
        assert_eq!(declared_name("Point<T>"), "Point");
        assert_eq!(declared_name("app::Point<T>"), "Point");
        assert_eq!(declared_name("  Point  "), "Point");
    }

    /// A declared package is matched by its manifest spelling and by the underscore
    /// spelling a Rust path uses, and nothing else is a package.
    #[test]
    fn declared_packages_match_both_spellings() {
        let packages = vec!["serde-yaml".to_string(), "serde".to_string()];

        assert_eq!(
            declared_package(&packages, "serde_yaml::Value"),
            Some("serde-yaml")
        );
        assert_eq!(
            declared_package(&packages, "serde::Serialize"),
            Some("serde")
        );
        assert_eq!(declared_package(&packages, "std::fmt"), None);
        assert_eq!(declared_package(&packages, "{a, b}"), None);
        assert_eq!(declared_package(&packages, ""), None);
    }

    #[test]
    fn globs_are_recognised_in_the_three_shapes() {
        assert!(is_glob("*"));
        assert!(is_glob("a::*"));
        assert!(is_glob("a::{*}"));
        assert!(!is_glob("a::B"));
        assert!(!is_glob("a::{b, c}"));
    }

    /// The frontend id and version are values with a policy, and a test pins them
    /// (RFC-003 §8.6): a version bump is what changes the `SnapshotId`, so it can never
    /// be incidental.
    #[test]
    fn frontend_id_and_version_are_pinned() {
        let frontend = RustFrontend::new();
        assert_eq!(frontend.id(), "rust-frontend");
        assert_eq!(frontend.version(), "0.2.0");
    }

    /// The descriptor publishes a language name and a capability claim, and never a
    /// grammar handle (RFC-003 §7.2, §8.2).
    #[test]
    fn descriptor_claims_the_four_shipped_kinds() {
        let frontend = RustFrontend::new();
        let descriptors = frontend.descriptors();
        assert_eq!(descriptors.len(), 1);
        assert_eq!(descriptors[0].language, "rust");
        assert_eq!(descriptors[0].extensions, vec!["rs".to_string()]);
        assert_eq!(
            descriptors[0].capabilities,
            vec![
                RelationKind::Contains,
                RelationKind::Declares,
                RelationKind::Implements,
                RelationKind::Imports,
            ]
        );
        assert!(!descriptors[0].capabilities.contains(&RelationKind::Calls));
        assert!(!descriptors[0].capabilities.contains(&RelationKind::Creates));
    }
}
