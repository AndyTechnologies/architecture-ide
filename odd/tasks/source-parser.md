# Feature: source parser and indexer passes 1–2

Issue #63. Branch `feat/63-indexer-source-parser`, created from `main` = `21164ca`.
Scope: a Tree-sitter syntax frontend behind an IR fact contract. The reference resolver
(pass 3) is a separate issue and is **out of scope** here.

## Specs

- **S1.** Parser independent of the graph, with Tree-sitter as the syntactic engine:
  verbatim from the request: "Implementar un parser independiente del grafo, utilizando
  Tree-sitter como motor de análisis sintáctico."
- **S2.** The contract the parser exposes, verbatim from the request:

  ```rust
  pub trait SourceParser {
      fn parse(
          &self,
          source: &str,
          language: Language,
      ) -> Result<ParseResult, ParseError>;
  }

  pub struct ParseResult {
      pub symbols: Vec<SymbolFact>,
      pub imports: Vec<ImportFact>,
      pub references: Vec<ReferenceFact>,
  }
  ```

  Amended by S5: the returned types are the IR fact classes, not a parallel vocabulary.
- **S3.** Design rules, verbatim: "El parser no conoce el grafo, los repositorios ni la
  persistencia." / "Tree-sitter es un detalle de infraestructura reemplazable." / "Cada
  lenguaje puede tener sus propias reglas de extracción." / "El parser extrae
  referencias, pero no las resuelve." / "No crear registros de gramáticas ni
  abstracciones adicionales innecesarias."
- **S4.** ~~Language order, verbatim from the request: "Primera implementación: comenzar
  con TypeScript, validar el contrato mediante pruebas y posteriormente incorporar Rust
  para comprobar que el diseño es realmente independiente del lenguaje."~~ **Superseded
  2026-12-09 by RFC-003 (Accepted) and the owner's decision (L7): Rust first, end to end;
  TypeScript afterwards, and its value is proving the model is language-neutral.**
- **S5.** Contract fit, verbatim: "los contratos deberán ajustarse a la Canonical IR
  existente en el repositorio." Concretely `docs/rfc/RFC-002-canonical-ir.md` §8:
  fact classes (§8.1), relations (§8.3), evidence (§8.4), identity inputs (§8.7),
  Rust ↔ TypeScript equivalents (§8.10), crate edges (§7.2, §8.8).
- **S6.** Consumption flow, verbatim from the request: the workspace is discovered, every
  directory and file is registered (pass 1), every file is parsed into symbols,
  imports, declarations and pending references (pass 2), and only then are references
  resolved and relations recorded (pass 3, out of scope).

  ```
  workspace = descubrirProyecto()
  // 1ª pasada: registrar estructura física
  // 2ª pasada: treeSitter.parse(archivo) -> extraer símbolos, registrar declaraciones, guardar referencias pendientes
  // 3ª pasada: buscar símbolo destino, resolver referencia, registrar relación
  verificarGrafo()
  ```
- **S7.** Substrate decision, from the owner on 2026-12-09: "A" / "la qu3nproposes" /
  "y pazos dev es quien lo hace", re-framed the same day against RFC-003 (L7). What
  stands: the entity, symbol and relation vocabularies, the §8.7 identity inputs and the
  five mandatory §8.4 evidence fields are built in `architecture-ir`.
  What does not stand, and is corrected here rather than quietly kept: there is **no
  `architecture-parsing` crate** — RFC-003 §7.2/§8.8 put a parser port in
  `architecture-application` and the parser in `architecture-infrastructure`, and a new
  crate would need a layer assignment the RFC refuses; and the relation core is **six**
  kinds (`Contains`, `Declares`, `Implements`, `Imports`, `Calls`, `Creates`), not three,
  with `References` and the other six deferred to the extended tier.
- **S8.** No existing identity moves: `node_id`, `edge_id`, `snapshot_id` and
  `warning_id` keep their inputs, their encoding and their pinned digests, as in #56.

## Tasks

- **T1** — Vocabularies and identities in `architecture-ir`: `EntityKind`/`EntityId`/`entity_id`
  (`entity.rs`), `SymbolKind`/`SymbolId`/`symbol_id` (`symbol.rs`),
  `RelationKind`/`RelationId`/`relation_id` (`relation.rs`), with every token pinned by a
  test. Spec: S5, S7, S8. Done: `f628258`, additive — no existing derivation or encoding
  moved, `cargo test -p architecture-ir` 50 passed, clippy and fmt clean, zero workspace
  edges.
- **T2** — Evidence record (§8.4, crate step IR-4): producer id + version, rule id +
  version, mode, content hash and input ids, riding on `Fact` and on the fact-set
  encoding. **Decided by the owner on 2026-12-09: the encoding gains the evidence
  section as mandatory, `IR_SCHEMA_VERSION` goes to 2 and the golden fixture is
  regenerated.** Nothing is persisted yet, so a single document shape is worth more
  than byte compatibility with a format nothing has written. Done: `3c4238b` —
  `evidence.rs` (kinds, producer, rule, location, record with §8.4 validation),
  `Fact.evidence` as a set so evidence is additive, `Fact::new` and `FactSet::insert`
  rejecting an empty set before mutating, schema 2, golden regenerated
  (`7b60ce88…`, 1695 bytes) by an ignored helper test. 45 + 6 + 8 tests pass, clippy and
  fmt clean, zero workspace edges. Spec: S5, S7.
- **T3** — The parser slice, shaped by RFC-003 as it is written, not as planned before
  reading it:
  - the **port** is `LanguageFrontend` in `architecture-application::ports`, beside the
    five that exist: `id()`, `version()`, `descriptors()`, and
    `extract(SourceInput, &ScopeKeys) -> Extracted { facts, parse }`; the fragment
    carries class, scope key, subject key, mode and attributes and **no id and no
    scope**, which is exactly `architecture_ir::fact::Fact`, so no fragment type is
    invented;
  - the **implementation** is a Rust frontend in `architecture-infrastructure` on
    Tree-sitter, and no parser, node or query-capture type may cross the port;
  - **four kinds ship**, not six: `Contains` (`mod_item` nesting), `Declares`
    (`function_item`, `struct_item`, `trait_item`, `const_item`, `field_declaration`),
    `Implements` (`impl_item` with its `trait` field) and `Imports`
    (`use_declaration.argument`). `Calls` and `Creates` are core but gated on RFC-004,
    and the seven deferred kinds stay out;
  - an unresolved end is an attribute (`rust:unresolved_reference`), never a relation;
  - `ParseRecord`/`ParseStatus` live at the **port**, not in the IR: RFC-003 `DR-LF-02`
    only *requests* the parse section on `FactSet`, and RFC-002 has not amended itself
    to carry it yet. When it does, the section lands additively on a document already
    at schema `2` — the two changes are independent and neither pre-empts the other;
  - tests: a golden fixture asserting the emitted kind set per construct, a malformed
    fixture that still yields the facts of its well-formed items, the frontend id and
    version pinned by a test, and a suite that passes twice unchanged.
  Spec: S1, S2, S3, S5, S7.
- **T4** — TypeScript frontend behind the same port, as the neutrality proof; a contract
  change needed to admit it is the finding that the design is not language-neutral.
  Spec: S4.
- **T6** — The symbol kind on a fact. Both frontends emit symbols and neither can say
  which kind, so `SymbolId`'s third input (§8.7: container, symbol kind, declared name,
  ordinal) does not exist and a `struct Point` and a `fn Point` in one module are one
  symbol. `Fact` gains `symbol_kind: Option<SymbolKind>`, set exactly when the class is
  `Symbol` and rejected otherwise, carried by both frontends and encoded additively — no
  schema bump, because §8.6's rule is additive ⇒ minor and the byte change is the same one
  §8.1 already documents for an added section; the golden is regenerated, not edited.
  Spec: S5, S7.
- **T5** — Indexer passes 1 and 2 over the port. Measured starting point: `run_indexing`
  goes discovery → hashing → snapshot → verify → complete, `LanguageFrontend` is
  constructed only by tests, no language detection exists (two hardcoded extension lists
  that do not consult `descriptors()`), and nothing in the pipeline holds a `FactSet`.
  Scope: a frontend-registry port in `architecture-application` (RFC-003 §7.3 wants the
  registry built in `apps/desktop` and injected), an implementation in infrastructure over
  the two frontends, and a pass 2 inside `run_indexing` that selects a frontend per
  admitted source file by extension, calls `extract` with the run's scope keys, accumulates
  the facts in a run-scoped `FactSet` and surfaces each file's parse status through the
  session — a `Failed` parse becomes a warning, `Partial` is counted, and a file no
  frontend claims is skipped without a warning. The facts are **held by the run and
  reported, not persisted**: `DR-LF-02` has not amended RFC-002 for the `parses` section
  and IR-9 has no assembler, so persisting would invent both. Resolution stays out of
  scope. Spec: S6.

## Slice boundary

The first slice is 2228 authored lines over four commits (`1e04d3d` the feature
document, `f628258` T1 vocabularies and identities, `50ae35d` the task record,
`3c4238b` T2 evidence), past the ~400-line review budget. It does not split by feature
without leaving a half vocabulary or a half document format behind, so the delivery
shape when publishing is a chained PR: this branch as the IR substrate slice, T3
onward as the next one.

## Log

- **L1** — Original request, verbatim:

  > workspace = descubrirProyecto()
  >
  > // Primera pasada
  > para cada directorio y archivo:
  >     registrar estructura física
  >
  > // Segunda pasada
  > para cada archivo de código:
  >     tree = treeSitter.parse(archivo)
  >     extraer símbolos
  >     registrar declaraciones
  >     guardar referencias pendientes
  >
  > // Tercera pasada
  > para cada referencia pendiente:
  >     buscar símbolo de destino
  >     resolver referencia
  >     registrar relación
  >
  > verificarGrafo()
  >
  > ### Implementación del parser — Architecture IDE
  >
  > Implementar un parser independiente del grafo, utilizando Tree-sitter como motor de
  > análisis sintáctico.
  >
  > ### Responsabilidades
  >
  > * Recibir el contenido de un archivo y su lenguaje, identificado previamente por el
  >   indexador.
  > * Seleccionar internamente la gramática correspondiente.
  > * Extraer símbolos, imports, declaraciones y referencias.
  > * Devolver la información mediante un modelo común, independiente del lenguaje y de
  >   Tree-sitter.
  >
  > ### Contrato propuesto
  >
  > ```rust
  > pub trait SourceParser {
  >     fn parse(
  >         &self,
  >         source: &str,
  >         language: Language,
  >     ) -> Result<ParseResult, ParseError>;
  > }
  >
  > pub struct ParseResult {
  >     pub symbols: Vec<SymbolFact>,
  >     pub imports: Vec<ImportFact>,
  >     pub references: Vec<ReferenceFact>,
  > }
  > ```
  >
  > ### Integración
  >
  > ```mermaid
  > flowchart TD
  >     A[Indexer] --> B[SourceParser]
  >     B --> C[Tree-sitter]
  >     C --> D[Extracción de información]
  >     D --> E[Canonical IR]
  >     E --> F[Graph Builder]
  >     E --> G[Reference Resolver]
  >     G --> F
  >     F --> H[ArchitectureGraph]
  > ```
  >
  > ### Reglas de diseño
  >
  > * El parser no conoce el grafo, los repositorios ni la persistencia.
  > * Tree-sitter es un detalle de infraestructura reemplazable.
  > * Cada lenguaje puede tener sus propias reglas de extracción.
  > * El parser extrae referencias, pero no las resuelve.
  > * No crear registros de gramáticas ni abstracciones adicionales innecesarias.
  >
  > Primera implementación: comenzar con TypeScript, validar el contrato mediante pruebas
  > y posteriormente incorporar Rust para comprobar que el diseño es realmente
  > independiente del lenguaje.
  >
  > Esta es la propuesta inicial de implementación; los contratos deberán ajustarse a la
  > Canonical IR existente en el repositorio.
  >
  > nada nosotros vamod hacer unnindexador paranrecorrer los archivosny extraer
  > loanarchivos y crear las relaciones entre el grapho abrenissuius y coloca que se va.
  > atrbajaar tengo estanidea con estanpropuesta de pseudo codido.
  >
  > mimpropuwsta
- **L2** — 2026-12-09, owner decision on the substrate: A (facts in `architecture-ir`),
  crate `architecture-parsing`, worked by `pazos-dev`. Approved and recorded on issue #63
  with the label `approved` kept beside `in-progress`.
- **L3** — 2026-12-09, open question raised by reading §8.3 against §8.7: a
  `RelationFact` carries `source: FactId, target: FactId`, while the parser must emit
  references it is forbidden to resolve (S3). RFC-002 does not say what identifies a
  target that has not been resolved yet. Pending owner decision, recorded on issue #63;
  T1 lands the parts that do not depend on the answer.
- **L4** — 2026-12-09, correction to the issue's own premise. The issue text and its
  first comment said `architecture-ir` held only `identity`: that measurement was taken
  on `docs/how-it-works` (`79e3c0c`), not on `main` (`21164ca`). On `main` the IR already
  owns the versioned `FactSet`, `FactId`/`fact_id`, `FactClass`, `FactMode`, the
  canonical encoder and the §8.12 attributes (IR-1, IR-2, #51, #56). T1 was re-scoped
  accordingly: it adds only the vocabularies and identities the fact envelope cannot
  mint, which are exactly the rows its own module documentation listed as blocked.
- **L5** — 2026-12-09, owner decisions on the two questions L3 left open: the relation
  record carries `target: Resolved(FactId) | Pending { written }` so the parser can emit
  references it must not resolve, and the §8.4 evidence section is **mandatory** with
  `IR_SCHEMA_VERSION` raised to 2 and the golden fixture regenerated. Both are carried
  into T2 (done) and T3.
- **L6** — 2026-12-09, correction inside T2's own output: `RuleRef::new` reported an
  empty rule id or version as `EmptyProducerId`/`EmptyProducerVersion`, whose messages
  talk about the producer. Fixed with `EmptyRuleId`/`EmptyRuleVersion` rather than left
  as a misleading error from an inherited type.
- **L7** — 2026-12-09, owner correction against RFC-003, verbatim from the PR review:
  "**Lenguaje primero: Rust.** El dueño lo confirmó hoy. TypeScript entra después, y su
  valor es probar que el modelo es neutral." / "**Sin crate nueva.** El parser va en
  `architecture-infrastructure` detrás de un puerto en `architecture-application`. Si
  hace falta una crate, es porque el puerto quedó mal, y eso se discute antes." /
  "**Los seis kinds**, no tres, y `References` espera al resolver." Consequences recorded
  in S4 and S7, and the tasks re-scoped: T3 is the port plus the Rust frontend, T4 is
  TypeScript as the neutrality proof, T5 is the indexer. The base of the original plan,
  `79e3c0c`, is not an ancestor of `main`: RFC-003 did not exist there.
- **L8** — 2026-12-09, the schema bump of T2 is registered as a dated amendment to
  RFC-002 §8.6 instead of living only in the code and in a PR body, because the document
  is the authority in this repository.
- **L9** — 2026-12-09, RFC-003 read in full before writing the parser, and it changes
  four things the earlier plan assumed: the port is `LanguageFrontend` in
  `architecture-application::ports` (not a crate of ours), the frontend registers an
  `id` and a `version` in `SnapshotIdentity.adapters` and a test pins both with no naming
  convention fixed anywhere, only four of the six core kinds are emittable before
  RFC-004 names the callee and the constructed type, and `DR-LF-02` merely requests the
  parse section on `FactSet` — "none of them is applied in this change" — so the parse
  record stays at the port until RFC-002 amends itself. T3 was rewritten to match.
- **L10** — 2026-12-09, the hole the merge fix left open is closed: a fact's mode and the
  mode of its own evidence records can no longer disagree (`FactError::EvidenceModeMismatch`),
  because §8.1 property 6 gives one classifier per fact. Recorded here because the review
  that found the evidence-merge defect named this as the next one of the same family.
- **L11** — 2026-12-09, T3 landed. The port is `LanguageFrontend` in
  `architecture-application::ports` and the implementation is
  `architecture-infrastructure::language::rust` on `tree-sitter 0.27.2` +
  `tree-sitter-rust 0.24.2` (workspace pins, per RFC-003 §8.1). The IR edge in
  `architecture-application` is approved by RFC-002 §7.2's own sentence that the assembler
  lives in Application; `docs/LAYERS.md` G3/G4 and RFC-002 §7.2/§7.3 carry dated
  corrections with freshly executed `cargo tree` output, so the documents and the tree
  stop contradicting. Fixtures live in `crates/architecture-infrastructure/tests/fixtures/rust/`.
  Measured: 25 application + 150 infrastructure + 6 frontend + 4 precedent tests pass twice
  unchanged; clippy `-D warnings`, `cargo fmt --all --check` and `check-docs.py` all clean;
  `cargo tree -p architecture-application --edges normal` shows no parser. Consequences
  recorded rather than hidden: the snapshot adapter axis gains `("rust-frontend","0.1.0")`,
  so every subsequent `SnapshotId` changes while fact ids do not (§8.6), and two tests make
  that visible. Gaps named for the next slice: a `Fact` still carries no symbol kind, so
  `SymbolId` cannot distinguish a struct from a function of the same name; two `use` lines
  of one module importing the same package collapse onto one relation key, so `rust:glob`
  is not yet trustworthy; and RFC-002 §8.1 says `FactSet` carries `parses` while the IR
  does not have the field, because `DR-LF-02` is still a request.
- **L12** — 2026-12-09, T4 landed and the neutrality claim survived contact: the
  `LanguageFrontend` port, `architecture-ir` and `language/rust.rs` were **not touched** to
  admit TypeScript (`git diff --name-only` on those paths: zero files). The frontend is
  `language::typescript` on `tree-sitter-typescript 0.23.2`, id `ts-frontend`, version
  `0.1.0`, emitting the same four kinds through RFC-002 §8.10's equivalence table, with
  the `ts:` namespace closed at `ts:type_only`, `ts:inline_module` and
  `ts:unresolved_reference`. The proof is a test with 13 rows, each pairing an existing
  unmodified Rust fixture with a TypeScript one and asserting both the RFC expectation and
  `ts_set == rust_set`. Measured: 25 + 157 + 6 + 9 + 4 tests, two runs with identical
  totals; clippy, `fmt --all --check` and `check-docs.py` clean; no parser reachable from
  `architecture-application` or `architecture-ir`. The snapshot adapter axis gains a sixth
  pair, so every `SnapshotId` changes again while fact ids do not. Gaps carried forward,
  unchanged: no symbol kind on a fact, relation ends in the subject key until IR-5, and no
  `parses` section until RFC-002 amends for `DR-LF-02`.
- **L13** — 2026-12-09, T6 landed, and its own risk list produced the defect that mattered:
  with the kind expressible but absent from the subject key, two declarations of one name
  still shared a `FactId` and the evidence merge unioned them into one fact asserting two
  different things. The subject key now carries the kind
  (`symbol:<kind>:<container>::<name>`), a `Declares` end that names a just-emitted
  declaration moves with it, and both frontends go to `0.2.0` because what they emit
  changed — §8.6 makes the extractor set a versioning axis exactly so that is not hidden.
  Regression tests in both languages: a struct and a function of the same name are two
  facts, two ids, two kinds, no merge. Measured: 279 tests across the three crates, two runs
  with identical counts; clippy, `fmt --all --check` and `check-docs.py` clean. The IR
  document golden moved once, regenerated by its helper (`ef5394e7…`, 2084 bytes), and
  `fact_id_golden` did not move: the kind is not a `FactId` input. Still open and stated:
  ends the syntax cannot resolve stay untagged paths, and `FactSet::insert` does not police
  a caller-supplied id that puts two kinds on one fact, because the frontends can no longer
  produce one.
- **L14** — 2026-12-09, T5 landed: the indexer actually parses. A `FrontendRegistry` port
  selects a frontend by descriptor-claimed extension, infrastructure implements it over
  both frontends, and `apps/desktop` builds and injects it once (RFC-003 §7.3). Pass 2 runs
  inside `run_indexing` after the snapshot id is derived and before the snapshot is sealed,
  accumulating one run-scoped `FactSet` and one parse record per canonical path; `Failed`
  is a `ParserError` warning, `Partial` is counted, unclaimed source is skipped unread. The
  facts are held and reported, never persisted, because `DR-LF-02` has not amended RFC-002
  and IR-9 has no assembler. Measured: 26 application + 161 infrastructure + 49 transport +
  34 desktop tests, infrastructure run twice with identical totals; clippy `-D warnings`,
  `fmt --all --check` and `check-docs.py` clean; `cargo tree -p architecture-application`
  still finds no parser. Two pre-existing or inherited defects surfaced and were fixed or
  named: a `run_indexing` session copy that rolled the published status back to `Pending`
  (fixed with `advance()`), and the facts-in-memory boundary that a later step must persist
  once the parse section exists. Still open: no package coordinates reach a frontend, so a
  package import stays unresolved; `.tsx`/`.js`/`.jsx` are source to the walker and claimed
  by nobody; pass 2 re-reads each claimed file.

