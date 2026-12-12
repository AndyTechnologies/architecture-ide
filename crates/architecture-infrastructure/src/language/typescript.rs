//! The TypeScript frontend: Tree-sitter's TypeScript grammar behind
//! `ports::LanguageFrontend`, and RFC-003 §8.9's neutrality proof — the same four
//! kinds from a different grammar.
//!
//! RFC-002 §8.10's equivalence table is what this module implements: `Contains` is
//! module composition (`export * from './x'`, a `namespace`), `Imports` is an import
//! of a declared dependency package, `Implements` is `class T implements I`, and
//! `Declares` is a declaration and its members. `Calls`, `Creates` and the seven
//! deferred kinds stay out, so a call or a `new` is an unresolved reference under the
//! `ts:` prefix and never a relation (§8.2, §8.5).
//!
//! # Canonical keys this frontend emits
//!
//! The same four shapes `language::rust` emits, so the pipeline reads both languages
//! the same way:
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
//! key — a class member's `Declares` source is its class; an end the syntax leaves
//! unresolved — an implemented interface — stays a `<module key>::<name>` path
//! (RFC-003 §8.5).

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

/// Producer id of this frontend, as RFC-002 §8.10's worked equivalence names it.
pub const ID: &str = "ts-frontend";

/// Producer version (RFC-003 §8.6): it changes when what this frontend emits can
/// change — the grammar version, the wrapper vocabulary, the extractor logic, the symbol
/// kind set or the attribute key set — and never for a build timestamp, a commit hash or
/// a dirty tree.
pub const VERSION: &str = "0.2.0";

/// The language name this frontend answers to.
pub const LANGUAGE: &str = "typescript";

/// The file extensions this frontend reads, without the dot.
pub const EXTENSIONS: &[&str] = &["ts"];

/// The four core kinds this frontend can prove (RFC-003 §8.2), the same four the Rust
/// frontend claims: a second language is a second producer, not a wider contract.
pub const CAPABILITIES: &[RelationKind] = &[
    RelationKind::Contains,
    RelationKind::Declares,
    RelationKind::Implements,
    RelationKind::Imports,
];

/// The attribute keys this frontend emits. RFC-003 §8.4 rule 1 gives a second owner
/// its own namespace, so this is the closed `ts:` set and no `rust:` key appears.
const KEY_TYPE_ONLY: &str = "ts:type_only";
const KEY_INLINE_MODULE: &str = "ts:inline_module";
const KEY_UNRESOLVED_REFERENCE: &str = "ts:unresolved_reference";

/// Tags that keep the two canonical key spaces apart.
const RELATION_TAG: &str = "rel:";
const PACKAGE_TAG: &str = "package:";
const SYMBOL_TAG: &str = "symbol:";

/// The TypeScript frontend.
#[derive(Debug, Clone)]
pub struct TypeScriptFrontend {
    descriptors: Vec<LanguageDescriptor>,
}

impl TypeScriptFrontend {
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
            .set_language(&tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into())
            .ok()?;
        parser.parse(content, None)
    }
}

impl Default for TypeScriptFrontend {
    fn default() -> Self {
        Self::new()
    }
}

impl LanguageFrontend for TypeScriptFrontend {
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
        // The file is a module, and that module is the root of the tree (RFC-003 §8.3).
        extraction.emit_entity(&keys.module_path, root, AttributeMap::new());
        extraction.walk_statements(root, &keys.module_path);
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
    (Kind::ExportStatement, "export_statement"),
    (Kind::ImportStatement, "import_statement"),
    (Kind::ExpressionStatement, "expression_statement"),
    (Kind::InternalModule, "internal_module"),
    (Kind::FunctionDeclaration, "function_declaration"),
    (Kind::ClassDeclaration, "class_declaration"),
    (Kind::InterfaceDeclaration, "interface_declaration"),
    (Kind::LexicalDeclaration, "lexical_declaration"),
    (Kind::VariableDeclarator, "variable_declarator"),
    (Kind::ClassHeritage, "class_heritage"),
    (Kind::ImplementsClause, "implements_clause"),
    (Kind::MethodDefinition, "method_definition"),
    (Kind::PublicFieldDefinition, "public_field_definition"),
    (Kind::PropertySignature, "property_signature"),
    (Kind::CallExpression, "call_expression"),
    (Kind::NewExpression, "new_expression"),
    (Kind::StringFragment, "string_fragment"),
    (Kind::TypeKeyword, "type"),
    (Kind::ConstKeyword, "const"),
];

/// One node kind this frontend reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    ExportStatement,
    ImportStatement,
    ExpressionStatement,
    InternalModule,
    FunctionDeclaration,
    ClassDeclaration,
    InterfaceDeclaration,
    LexicalDeclaration,
    VariableDeclarator,
    ClassHeritage,
    ImplementsClause,
    MethodDefinition,
    PublicFieldDefinition,
    PropertySignature,
    CallExpression,
    NewExpression,
    StringFragment,
    TypeKeyword,
    ConstKeyword,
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

    /// The symbol kind a declaration of this construct asserts (RFC-002 §8.2, §8.10).
    /// A class method is a `Function` and a class or interface member a `Field`, so the
    /// member's kind never depends on the type that declares it. A
    /// `variable_declarator` is absent here on purpose: it declares something only
    /// under `const`, and that is the caller's context, not the construct's.
    fn symbol_kind(self) -> Option<SymbolKind> {
        match self {
            Self::FunctionDeclaration | Self::MethodDefinition => Some(SymbolKind::Function),
            Self::ClassDeclaration => Some(SymbolKind::Class),
            Self::InterfaceDeclaration => Some(SymbolKind::Interface),
            Self::PublicFieldDefinition | Self::PropertySignature => Some(SymbolKind::Field),
            _ => None,
        }
    }
}

/// The members of a class this frontend declares, and the members of an interface.
const CLASS_MEMBERS: &[Kind] = &[Kind::MethodDefinition, Kind::PublicFieldDefinition];
const INTERFACE_MEMBERS: &[Kind] = &[Kind::PropertySignature];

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
    /// Walk a body — the program or a namespace — one statement at a time, in tree
    /// order.
    fn walk_statements(&mut self, body: Node<'_>, module_key: &str) {
        for index in 0..body.named_child_count() {
            let Some(statement) = body.named_child(index as u32) else {
                continue;
            };
            self.walk_statement(statement, module_key);
        }
    }

    /// One statement (RFC-003 §8.3's construct table, read through RFC-002 §8.10).
    fn walk_statement(&mut self, statement: Node<'_>, module_key: &str) {
        let Some(kind) = Kind::of(&statement) else {
            return;
        };
        match kind {
            Kind::ExportStatement => self.walk_export(statement, module_key),
            Kind::ImportStatement => self.walk_import(statement, module_key),
            // `namespace x { … }` arrives wrapped in an expression statement.
            Kind::ExpressionStatement => {
                if let Some(inner) = only_named_child(statement)
                    && Kind::of(&inner) == Some(Kind::InternalModule)
                {
                    self.walk_internal_module(inner, module_key);
                }
            }
            Kind::InternalModule => self.walk_internal_module(statement, module_key),
            Kind::FunctionDeclaration | Kind::ClassDeclaration | Kind::InterfaceDeclaration => {
                self.walk_declaration(statement, module_key);
            }
            Kind::LexicalDeclaration => self.walk_lexical_declaration(statement, module_key),
            _ => {}
        }
    }

    /// `export …`: the declaration it wraps, or the module a re-export composes with
    /// (RFC-002 §8.10's module-composition row).
    fn walk_export(&mut self, statement: Node<'_>, module_key: &str) {
        if let Some(declaration) = statement.child_by_field_name("declaration") {
            self.walk_statement(declaration, module_key);
            return;
        }
        let Some(source) = statement.child_by_field_name("source") else {
            return;
        };
        let specifier = self.string_value(source).to_string();
        match module_name(&specifier) {
            Some(name) => {
                let module = join(module_key, &name);
                let mut attributes = AttributeMap::new();
                attributes.insert(KEY_INLINE_MODULE, AttributeValue::Bool(false));
                self.emit_entity(&module, statement, attributes);
                self.emit_relation(
                    RelationKind::Contains,
                    module_key,
                    &module,
                    statement,
                    AttributeMap::new(),
                );
            }
            // A bare specifier names a package, not a module of this tree, and naming
            // its far end is RFC-004's work (§8.5).
            None => self.add_unresolved(
                module_key,
                &specifier,
                Kind::ExportStatement.token(),
                statement,
            ),
        }
    }

    /// `namespace x { … }`: the module entity, the `Contains` from its container and its
    /// own statements.
    fn walk_internal_module(&mut self, statement: Node<'_>, module_key: &str) {
        let Some(name) = self.field_text(statement, "name").map(str::to_string) else {
            return;
        };
        let module = join(module_key, &name);
        let body = statement.child_by_field_name("body");
        let mut attributes = AttributeMap::new();
        attributes.insert(KEY_INLINE_MODULE, AttributeValue::Bool(body.is_some()));
        self.emit_entity(&module, statement, attributes);
        self.emit_relation(
            RelationKind::Contains,
            module_key,
            &module,
            statement,
            AttributeMap::new(),
        );
        if let Some(body) = body {
            self.walk_statements(body, &module);
        }
    }

    /// A module-level declaration: its symbol, the `Declares` from its module, and what
    /// its own body declares.
    fn walk_declaration(&mut self, item: Node<'_>, module_key: &str) {
        let Some(symbol_kind) = Kind::of(&item).and_then(Kind::symbol_kind) else {
            return;
        };
        let Some(symbol) = self.declare(item, module_key, symbol_kind) else {
            return;
        };
        match Kind::of(&item) {
            Some(Kind::ClassDeclaration) => {
                self.walk_implements(item, &symbol, module_key);
                self.walk_members(item, &symbol, CLASS_MEMBERS);
            }
            Some(Kind::InterfaceDeclaration) => {
                self.walk_members(item, &symbol, INTERFACE_MEMBERS);
            }
            _ => self.collect_unresolved(item, &symbol),
        }
    }

    /// `const A = 1`: a constant is a declared name. A `let` binding is mutable state
    /// and not a declaration of the module's surface.
    fn walk_lexical_declaration(&mut self, item: Node<'_>, module_key: &str) {
        let is_const = item
            .child_by_field_name("kind")
            .is_some_and(|kind| Kind::of(&kind) == Some(Kind::ConstKeyword));
        if !is_const {
            return;
        }
        for index in 0..item.named_child_count() {
            let Some(declarator) = item.named_child(index as u32) else {
                continue;
            };
            if Kind::of(&declarator) != Some(Kind::VariableDeclarator) {
                continue;
            }
            if let Some(symbol) = self.declare(declarator, module_key, SymbolKind::Const) {
                self.collect_unresolved(declarator, &symbol);
            }
        }
    }

    /// `class T implements I, J`: one `Implements` per implemented interface, whose
    /// target is keyed from the module (RFC-003 §8.3). `extends` is not this kind.
    fn walk_implements(&mut self, item: Node<'_>, owner: &str, module_key: &str) {
        for index in 0..item.named_child_count() {
            let Some(heritage) = item.named_child(index as u32) else {
                continue;
            };
            if Kind::of(&heritage) != Some(Kind::ClassHeritage) {
                continue;
            }
            for clause_index in 0..heritage.named_child_count() {
                let Some(clause) = heritage.named_child(clause_index as u32) else {
                    continue;
                };
                if Kind::of(&clause) != Some(Kind::ImplementsClause) {
                    continue;
                }
                for interface_index in 0..clause.named_child_count() {
                    let Some(interface) = clause.named_child(interface_index as u32) else {
                        continue;
                    };
                    let target = join(module_key, declared_name(self.text(interface)));
                    self.emit_relation(
                        RelationKind::Implements,
                        owner,
                        &target,
                        item,
                        AttributeMap::new(),
                    );
                }
            }
        }
    }

    /// The members of a class or an interface: what the body declares belongs to the
    /// type, so every member is a `Declares` from it.
    fn walk_members(&mut self, item: Node<'_>, owner: &str, members: &[Kind]) {
        let Some(body) = item.child_by_field_name("body") else {
            return;
        };
        for index in 0..body.named_child_count() {
            let Some(member) = body.named_child(index as u32) else {
                continue;
            };
            let Some(kind) = Kind::of(&member) else {
                continue;
            };
            if !members.contains(&kind) {
                continue;
            }
            let Some(symbol_kind) = kind.symbol_kind() else {
                continue;
            };
            if let Some(symbol) = self.declare(member, owner, symbol_kind) {
                self.collect_unresolved(member, &symbol);
            }
        }
    }

    /// `import … from '<specifier>'`: an `Imports` when the specifier names a declared
    /// dependency package, the unresolved-reference attribute when it does not
    /// (RFC-003 §8.3, §8.5). A relative specifier names a location in this tree, and
    /// naming that location's far end needs the workspace inventory, not a file.
    fn walk_import(&mut self, item: Node<'_>, module_key: &str) {
        let Some(source) = item.child_by_field_name("source") else {
            return;
        };
        let specifier = self.string_value(source).to_string();
        let type_only = (0..item.child_count())
            .filter_map(|index| item.child(index))
            .any(|child| Kind::of(&child) == Some(Kind::TypeKeyword));
        match declared_package(self.keys.packages.as_slice(), &specifier).map(str::to_string) {
            Some(package) => {
                let target = format!("{PACKAGE_TAG}{package}");
                let mut attributes = AttributeMap::new();
                attributes.insert(KEY_TYPE_ONLY, AttributeValue::Bool(type_only));
                self.emit_relation(RelationKind::Imports, module_key, &target, item, attributes);
            }
            None => {
                self.add_unresolved(module_key, &specifier, Kind::ImportStatement.token(), item)
            }
        }
    }

    /// Emit one declared name: its symbol fact, of the kind its construct asserts, and
    /// the `Declares` from its container.
    fn declare(
        &mut self,
        item: Node<'_>,
        container_key: &str,
        symbol_kind: SymbolKind,
    ) -> Option<String> {
        let name = self.field_text(item, "name")?.to_string();
        let symbol = symbol_key(symbol_kind, container_key, &name);
        self.emit_symbol(&symbol, symbol_kind, item);
        self.emit_relation(
            RelationKind::Declares,
            container_key,
            &symbol,
            item,
            AttributeMap::new(),
        );
        Some(symbol)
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
    /// not a `Calls` and a `new` is not a `Creates` until RFC-004 can name the far end.
    fn collect_unresolved(&mut self, node: Node<'_>, referrer: &str) {
        if let Some(kind) = Kind::of(&node) {
            let field = match kind {
                Kind::CallExpression => Some("function"),
                Kind::NewExpression => Some("constructor"),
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

    /// The contents of a string node, without its quotes.
    fn string_value(&self, node: Node<'_>) -> &str {
        for index in 0..node.named_child_count() {
            if let Some(fragment) = node.named_child(index as u32)
                && Kind::of(&fragment) == Some(Kind::StringFragment)
            {
                return self.text(fragment);
            }
        }
        self.text(node).trim_matches(['\'', '"'])
    }

    fn text(&self, node: Node<'_>) -> &str {
        node.utf8_text(self.content.as_bytes()).unwrap_or("")
    }
}

/// The only named child of a node, when it has exactly one.
fn only_named_child(node: Node<'_>) -> Option<Node<'_>> {
    (node.named_child_count() == 1)
        .then(|| node.named_child(0))
        .flatten()
}

/// Join a container key and a declared name into one canonical key.
fn join(container: &str, name: &str) -> String {
    format!("{container}::{name}")
}

/// The canonical key of a symbol fact: its kind, its container and its declared name.
fn symbol_key(kind: SymbolKind, container: &str, name: &str) -> String {
    format!("{SYMBOL_TAG}{}:{container}::{name}", kind.canonical_token())
}

/// The module a relative specifier names, in canonical `::` form: `'./dir/x'` is
/// `dir::x`. A bare specifier names a package and not a module of this tree.
fn module_name(specifier: &str) -> Option<String> {
    if !specifier.starts_with('.') {
        return None;
    }
    let mut rest = specifier;
    while let Some(next) = rest.strip_prefix("./").or_else(|| rest.strip_prefix("../")) {
        rest = next;
    }
    let segments: Vec<&str> = rest
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(strip_extension)
        .collect();
    (!segments.is_empty()).then(|| segments.join("::"))
}

/// A path segment without its extension.
fn strip_extension(segment: &str) -> &str {
    segment.split_once('.').map_or(segment, |(name, _)| name)
}

/// The declared dependency package a specifier names, if any. A relative specifier
/// names a location in this tree, so it is never a package.
fn declared_package<'a>(packages: &'a [String], specifier: &str) -> Option<&'a str> {
    if specifier.is_empty() || specifier.starts_with('.') {
        return None;
    }
    let segments: Vec<&str> = specifier.split('/').collect();
    let root = if specifier.starts_with('@') {
        segments
            .iter()
            .take(2)
            .copied()
            .collect::<Vec<_>>()
            .join("/")
    } else {
        segments.first().copied().unwrap_or(specifier).to_string()
    };
    packages
        .iter()
        .find(|package| package.as_str() == specifier || package.as_str() == root)
        .map(String::as_str)
}

/// The canonical key of a relation: its kind and both ends.
fn relation_key(kind: RelationKind, source: &str, target: &str) -> String {
    format!("{RELATION_TAG}{}:{source}|{target}", kind.canonical_token())
}

/// The declared name of an implemented interface: after the last qualified separator,
/// before any type arguments. RFC-004 owns what the name means; this only refuses to
/// key a symbol on punctuation.
fn declared_name(text: &str) -> &str {
    let name = text.trim();
    let name = name.rsplit(['.', ':']).next().unwrap_or(name);
    name.split('<').next().unwrap_or(name).trim()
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
            serde_json::from_str(tree_sitter_typescript::TYPESCRIPT_NODE_TYPES)
                .expect("the grammar ships JSON");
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

    #[test]
    fn node_kinds_round_trip_through_the_table() {
        for (kind, token) in NODE_KINDS {
            assert_eq!(kind.token(), *token);
        }
    }

    #[test]
    fn module_names_drop_relatives_and_extensions() {
        assert_eq!(module_name("./inner"), Some("inner".to_string()));
        assert_eq!(
            module_name("./dir/inner.ts"),
            Some("dir::inner".to_string())
        );
        assert_eq!(module_name("../up"), Some("up".to_string()));
        assert_eq!(module_name("./"), None);
        assert_eq!(module_name("serde"), None);
        assert_eq!(module_name("./local"), Some("local".to_string()));
    }

    #[test]
    fn declared_packages_match_the_specifier_and_its_root() {
        let packages = vec!["@scope/pkg".to_string(), "serde".to_string()];

        assert_eq!(declared_package(&packages, "serde"), Some("serde"));
        assert_eq!(declared_package(&packages, "serde/foo"), Some("serde"));
        assert_eq!(
            declared_package(&packages, "@scope/pkg"),
            Some("@scope/pkg")
        );
        assert_eq!(
            declared_package(&packages, "@scope/pkg/sub"),
            Some("@scope/pkg")
        );
        assert_eq!(declared_package(&packages, "./local"), None);
        assert_eq!(declared_package(&packages, "react"), None);
        assert_eq!(declared_package(&packages, ""), None);
    }

    #[test]
    fn declared_names_drop_qualifiers_and_generics() {
        assert_eq!(declared_name("Shape"), "Shape");
        assert_eq!(declared_name("app.Shape"), "Shape");
        assert_eq!(declared_name("Shape<T>"), "Shape");
        assert_eq!(declared_name("  Shape  "), "Shape");
    }

    /// The frontend id and version are values with a policy, and a test pins them
    /// (RFC-003 §8.6).
    #[test]
    fn frontend_id_and_version_are_pinned() {
        let frontend = TypeScriptFrontend::new();
        assert_eq!(frontend.id(), "ts-frontend");
        assert_eq!(frontend.version(), "0.2.0");
    }

    #[test]
    fn descriptor_claims_the_four_shipped_kinds() {
        let frontend = TypeScriptFrontend::new();
        let descriptors = frontend.descriptors();
        assert_eq!(descriptors.len(), 1);
        assert_eq!(descriptors[0].language, "typescript");
        assert_eq!(descriptors[0].extensions, vec!["ts".to_string()]);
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
