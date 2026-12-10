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
- **S4.** Language order, verbatim: "Primera implementación: comenzar con TypeScript,
  validar el contrato mediante pruebas y posteriormente incorporar Rust para comprobar
  que el diseño es realmente independiente del lenguaje."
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
- **S7.** Substrate decision, approved by the owner on 2026-12-09, verbatim: "A" /
  "la qu3nproposes" (crate name) / "y pazos dev es quien lo hace". Frozen by that
  approval: `EntityFact`, `SymbolFact` and `RelationFact` limited to `Imports`,
  `Declares` and `References`, the §8.7 identity inputs and the five mandatory §8.4
  evidence fields are built in `architecture-ir`; the parser crate is
  `architecture-parsing` in `crates/`, inside Infrastructure; `ResolutionFact`,
  `AttributeFact`, `Component` and the relations `Composes`, `Creates`, `DelegatesTo`,
  `Emits`, `SubscribesTo` stay out.
- **S8.** No existing identity moves: `node_id`, `edge_id`, `snapshot_id` and
  `warning_id` keep their inputs, their encoding and their pinned digests, as in #56.

## Tasks

- **T1** — Fact substrate in `architecture-ir`: fact classes, entity and symbol kinds,
  relation kind tokens, evidence record, and the `FactId`/`EntityId`/`SymbolId`/
  `RelationId` derivations. Spec: S5, S7, S8. Route: worker, surface
  `crates/architecture-ir/src/`. Commit: _pending_.
- **T2** — `architecture-parsing` crate: `SourceParser` contract, `ParseResult` over IR
  facts, TypeScript frontend, fixtures and contract tests. Spec: S1–S5, S7. Commit:
  _pending_.
- **T3** — Rust frontend on the same contract without changing it; a contract change is
  the finding that the design is not language-independent. Spec: S4. Commit: _pending_.
- **T4** — Indexer passes 1 and 2 over the contract: physical structure, per-file
  extraction, pending references kept unresolved. Spec: S6. Commit: _pending_.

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
