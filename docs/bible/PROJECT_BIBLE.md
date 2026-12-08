# Project Bible — architecture-ide

**Document version:** 1.0  
**Status:** Approved product and MVP architecture baseline  
**Product version target:** 1.0  
**Current implementation status:** Foundation only; the architecture-analysis product is planned, not yet implemented.

> **Partially historical: the product contract below still stands; its §7 transport and
> one §8 row do not.** The document was written as the v1.0 product and MVP architecture
> baseline while the backend was a single crate whose only transport was Tauri IPC. Two
> present-tense claims are no longer true:
>
> - **§7 System architecture** draws `Tauri IPC / Commands + Channels` as the only edge
>   between frontend and backend, and **§7.1** says to "request graph projections and
>   analysis results through typed IPC wrappers". The business transport is gRPC over
>   Protocol Buffers with gRPC-Web for the WebView (ADR-032, ADR-033, ADR-034);
>   `proto/architecture/v1/*.proto` is the contract; `invoke` still carries the deprecated
>   business commands until F9.
> - **§8 Technology baseline**, row *Graph algorithms*: "`petgraph` is a candidate —
>   Provisional". It is decided: root `Cargo.toml` pins `petgraph = "0.8.3"`, only
>   `architecture-infrastructure` may name it, and the choice is recorded in
>   `docs/rfc/f0.2/PETGRAPH-EVALUATION.md` §6 and ADR-030.
>
> Superseded for those parts by ADR-030 … ADR-034 and
> `docs/rfc/RFC-001-refactor-grpc.md` (Accepted 2026-12-07 for F1–F7). Everything else —
> the product definition, principles, scope, viewpoints, safety boundaries and release
> criteria — remains in force. The body is kept unedited.

## 1. Product definition

`architecture-ide` is a desktop development environment centered on understanding, visualizing and eventually evolving software architecture. It is deliberately **not a traditional source-code editor**.

The product's architectural definition is:

> The conceptual and high-level structural model of a system that defines its components, their relationships, their behavior, and the design decisions that guide its operation and evolution.

For the MVP, `architecture-ide` reconstructs the structural information that can be established from a source workspace and its recognized configuration/manifests. It converts that information into a deterministic, typed architecture graph and presents that graph through physical and logical views.

The engine must distinguish facts supported by source/configuration evidence from references it could not resolve. It must never invent a dependency merely because it appears plausible.

## 2. Product thesis

Software development workflows increasingly involve AI coding agents, generated changes and architectural decisions made across many files. A conventional editor is optimized around source text. `architecture-ide` is optimized around the structure that source code expresses.

The central artifact is therefore not the AST and not the diagram: it is the **Architecture Graph**, a normalized, typed, source-backed model that can be projected into multiple views.

- Tree-sitter ASTs are an analysis mechanism, not the domain model.
- The Architecture Graph is the canonical structural result.
- The visual canvas is a projection of the graph, not an independent source of truth.
- AI does not participate in source indexing, graph construction, dependency resolution or deterministic layout in the MVP.

## 3. Product principles

1. **Architecture-first:** optimize for understanding components, boundaries and dependencies, not editing text.
2. **Deterministic by contract:** same source snapshot, configuration and toolchain identities produce the same normalized graph and MVP layout.
3. **Evidence before inference:** every extracted node/edge must have provenance; unresolved or ambiguous analysis becomes a warning, never a fabricated edge.
4. **Physical and logical perspectives:** users can inspect the filesystem organization and the language/package/module organization of the same workspace.
5. **One canonical graph, multiple projections:** views must not fork or duplicate the underlying facts.
6. **Language adapters:** language support is capability-based and incrementally extensible.
7. **Rust owns analysis:** indexing, parsing, extraction, resolution, graph construction and analysis execute in Rust.
8. **React owns presentation:** React manages the desktop experience and renders graph projections; it does not reimplement analysis logic.
9. **Safe static analysis:** never execute project scripts, build systems, tests, hooks or arbitrary repository code to understand a project.
10. **Measured performance:** establish baselines and optimize measured bottlenecks; do not promise unverified throughput.
11. **Testability:** the domain and engine remain testable without starting Tauri or React.
12. **Extensible, not pluginized yet:** define stable internal adapter contracts; postpone third-party plugin loading.

## 4. Product boundaries

### 4.1 Included in the MVP

- Open multiple workspaces/projects in separate UI tabs.
- Discover projects and packages, including supported Rust and JS/TS workspace/monorepo arrangements.
- Detect supported languages and relevant manifests/configuration files.
- Respect `.gitignore`, `.ignore` and `.archide.ignore`.
- Generate `.archide.ignore` with standard defaults when absent, without overwriting an existing file.
- Parse Rust, TypeScript, JavaScript, TSX and JSX sources using Tree-sitter grammars.
- Extract the physical and logical structure needed for project-level and module-level views.
- Resolve imports/dependencies up to the declared MVP scope (see `INDEXING_AND_LANGUAGE_ADAPTERS.md`).
- Track unresolved and ambiguous imports in a warnings area.
- Build, normalize, hash and persist architecture graph snapshots.
- Generate deterministic hierarchical layouts for the MVP.
- Display physical and logical viewpoints, language badges, contextual explorer, architecture canvas, inspector and per-workspace indexing status.
- Run multiple indexing sessions concurrently for different workspaces/projects, with per-session progress, cancellation and retry after cancellation.
- Provide a first `Architecture Analysis` feature with basic graph-derived metrics and diagnostics.
- Run cross-platform on Linux, macOS and Windows.

### 4.2 Explicitly excluded

- Traditional source-code editor: **never a product goal**.
- Editing source code: **never a product goal**.
- Automatic source refactoring: **never a product goal**.
- WYSIWYG editing of architecture diagrams: deferred beyond MVP.
- Built-in AI agents: deferred beyond MVP.
- Chat with a project: not planned.
- AI-generated architectural recommendations: a possible long-term feature, not MVP.
- AI-generated or AI-inferred graph facts: prohibited in the deterministic indexing pipeline.
- MCP/agent API: not an MVP priority.
- Deep semantic analysis equivalent to complete compiler/type-checker knowledge.
- Runtime tracing, dynamic behavior analysis and execution of project code.
- Arbitrary plugin loading or third-party extension sandboxing.
- Full support for every language feature or every package manager in v1.0.

## 5. Architecture levels and viewpoints

The product recognizes four conceptual levels. The MVP renders the first two; the remaining levels are documented for later evolution.

| Level | Name | Primary information | MVP |
|---|---|---|---|
| 1 | Project Architecture | Workspace, projects, packages, major components and their dependencies | Yes |
| 2 | Module Architecture | Directories, files, language modules and module dependencies | Yes |
| 3 | Symbol Architecture | Classes, traits, interfaces, functions, methods and symbol relationships | Domain reservation / future view |
| 4 | Detailed Dependency Architecture | Calls, implementations, inheritance, type references and deeper semantic relationships | Future |

The user can select two independent dimensions:

- **Viewpoint:** Physical or Logical.
- **Abstraction:** Project or Module.

This creates four useful projections, not four separate graphs:

| Projection | Meaning |
|---|---|
| Physical / Project | Workspace and project boundaries, top-level directories/packages and major physical organization. |
| Physical / Module | Directory and file hierarchy. |
| Logical / Project | Projects, packages, language workspaces and recognized component/package dependencies. |
| Logical / Module | Language modules and their resolved import/dependency relationships. |

`Symbol` and future detailed relationship types remain part of the documented domain vocabulary, but should not be rendered in MVP views.

## 6. Supported languages and capability policy

Primary MVP languages:

- Rust.
- TypeScript, including TSX.
- JavaScript, including JSX.

Tree-sitter is the common syntax engine. Grammar and parser configuration are selected per file/language mode. The architecture must not assume that a `.ts` file and `.tsx` file use identical grammar configuration, or that `.js` and `.jsx` have identical syntax settings.

The phrase **full support** means full support for the explicitly enumerated MVP capabilities and supported configuration patterns, not complete semantic understanding of a language. Unsupported syntax or resolution cases must be surfaced as diagnostics. New languages may implement only a subset of adapter capabilities and can gain capabilities incrementally.

## 7. System architecture

```text
┌──────────────────────────── FRONTEND ────────────────────────────┐
│ React + TypeScript                                               │
│ Workspace tabs · Explorer · Canvas · Inspector · Analysis panel  │
│ Typed API client · Per-workspace UI state                         │
└───────────────────────────────┬──────────────────────────────────┘
                                │ Tauri IPC
                                │ Commands + Channels
┌───────────────────────────────▼──────────────────────────────────┐
│ Tauri application boundary                                      │
│ IPC adapters · session registry · capability-gated native APIs   │
└───────────────────────────────┬──────────────────────────────────┘
                                │
┌───────────────────────────────▼──────────────────────────────────┐
│ Rust application / domain                                       │
│ Workspace management · indexing coordinator · session lifecycle  │
│ Domain model · graph projections · diagnostics                  │
└──────────────┬──────────────────────────────┬────────────────────┘
               │                              │
┌──────────────▼─────────────┐  ┌─────────────▼────────────────────┐
│ Analysis pipeline          │  │ Persistence                      │
│ ignore discovery           │  │ RON user/project config          │
│ bounded file reading       │  │ SQLite project index/cache       │
│ Tree-sitter parsing        │  │ versioned migrations             │
│ extraction + resolution    │  └──────────────────────────────────┘
│ Rayon CPU processing       │
│ canonical graph builder    │
│ deterministic layout       │
└────────────────────────────┘
```

### 7.1 Frontend responsibilities

- Render workspace tabs and workspace-specific state.
- Present physical/logical and project/module selectors.
- Display language detection and warnings.
- Render the Explorer, Architecture Canvas, Inspector and Architecture Analysis panel.
- Start, observe, cancel and retry indexing sessions.
- Request graph projections and analysis results through typed IPC wrappers.
- Keep view state local to the corresponding workspace tab.

Frontend must not parse source code, resolve imports, construct canonical graph edges or calculate authoritative architecture metrics.

### 7.2 Rust responsibilities

- Workspace and project discovery.
- File filtering, reading and hashing.
- Manifest/configuration adapters.
- Tree-sitter parser registry and language adapters.
- Syntax extraction and dependency resolution.
- Canonical domain model and Architecture Graph.
- Snapshot consistency validation.
- Persistence, caching and migrations.
- Session scheduling, cancellation, retry and progress.
- Graph projections, graph diagnostics, metrics and deterministic layout.

The domain and core engine must not depend on Tauri types. Tauri commands are thin adapters.

### 7.3 Concurrency

- `ignore` performs filesystem discovery and filtering.
- Rayon performs CPU-bound parsing/extraction/graph tasks using a bounded, application-wide worker pool.
- Multiple workspace sessions share the bounded pool; do not create an unbounded Rayon pool per project.
- No direct Tokio dependency is required for the initial engine.
- Tauri's own async/runtime facilities may be used at the application boundary to keep long-running operations off the UI/event loop. This does not make Tokio a domain-engine dependency.
- Cancellation is cooperative: workers check a session cancellation token at bounded checkpoints. In-flight non-interruptible parser operations finish before the session can settle.

## 8. Technology baseline

| Area | Selection | Status / responsibility |
|---|---|---|
| Desktop shell and IPC | Tauri v2 | Accepted; native application boundary. |
| UI | React + TypeScript | Accepted; visual experience. |
| Frontend build | Vite | Existing baseline. |
| Package manager | Bun | Existing repository baseline; preserve `bun.lock`. |
| Language parsing | Tree-sitter + language grammars | Accepted; syntax trees. |
| File discovery | `ignore` | Accepted; gitignore-compatible traversal/filtering. |
| CPU parallelism | Rayon | Accepted; bounded parallel processing. |
| Hashing | BLAKE3 | Accepted; content identity and snapshot manifests. |
| Serialization models | Serde | Accepted; typed contracts. |
| App/project configuration | RON | Accepted; human-editable Rust-oriented config. |
| JSON interchange | `serde_json` | Accepted; external interchange and dynamic JSON. |
| JSON Schema generation | Schemars | Accepted for schema-backed contracts where required; not a blocker for initial indexing. |
| JSON validation | `jsonschema` | Accepted for external JSON/schema validation where required. |
| Index/cache persistence | SQLite | Accepted; implementation crate choice remains subject to a short spike. |
| State-machine library | Statig | Deferred; explicit controller/state enum first. |
| Graph algorithms | Domain-owned graph types; `petgraph` is a candidate | Provisional; verify stable algorithms/ordering and avoid leaking dependency types into DTOs. |
| Graph renderer | React Flow / `@xyflow/react` is a candidate | Provisional; performance spike required; renderer must remain replaceable. |
| Semantic compiler integrations | rust-analyzer / TypeScript compiler services | Deferred; not needed for MVP scope. |
| Plugin runtime | None | Deferred; internal interfaces only. |

Preserve the existing repository's React 19, TypeScript strict, Vite, Tauri v2, Bun and Rust foundation unless a technical spike demonstrates a concrete incompatibility. Do not upgrade the entire toolchain as part of unrelated feature work.

## 9. Visual product experience

Each open workspace is represented by a tab. All visible project information must be scoped to the active tab and retained when switching tabs:

- Workspace/project name.
- Selected viewpoint and abstraction level.
- Detected languages.
- Contextual Explorer tree.
- Architecture Canvas graph projection.
- Selected node/edge and Inspector state.
- Warnings and Architecture Analysis state.
- Indexing progress and session status.

The main layout consists of:

1. **Workspace tabs:** multiple open workspaces.
2. **View controls:** Physical/Logical and Project/Module.
3. **Language indicators:** detected languages for the selected workspace.
4. **Explorer:** filesystem tree in Physical view; logical project/package/module hierarchy in Logical view.
5. **Architecture Canvas:** interactive, source-derived graph.
6. **Inspector:** selected node/edge metadata, evidence, dependencies and source location.
7. **Architecture Analysis:** graph-derived metrics and diagnostics.
8. **Bottom status area:** active workspace indexing status, progress, cancel/retry and warnings indicator.

The visual language should take inspiration from Archify's architecture diagrams: component cards, clear grouping/boundaries, labeled directional connectors and readable routing. Dependency analysis can take inspiration from Archify Atlas as a separate perspective. Do not copy Archify's implementation or constrain architecture-ide to a small fixed node count.

Large graphs must use hierarchical aggregation, filtering, expand-on-demand and viewport-aware rendering. Canvas technology is replaceable and must not determine the canonical graph model.

## 10. Architecture Analysis

`Architecture Analysis` is a separate feature derived from the Architecture Graph. It does not mutate or invent graph facts.

MVP diagnostics/metrics:

- Incoming and outgoing dependency counts.
- Isolated nodes/components.
- Unresolved and ambiguous imports.
- External dependency counts where recognized.
- Dependency cycles in the supported graph projection.
- Descriptive coupling indicators (for example, fan-in/fan-out).

Deferred: cyclomatic complexity, code hotspots, semantic impact analysis, policy/rule packs and recommendations. Do not label a descriptive metric as a quality judgment without an explicit rule and evidence.

## 11. Persistence principles

- Global user preferences are stored outside workspaces in the platform-appropriate application configuration directory using RON.
- Project-specific settings live in `<workspace>/.architecture-ide/config.ron` and are versioned.
- If no `.archide.ignore` exists, create it at the selected workspace root with the default exclusions; never overwrite or silently regenerate an existing file.
- SQLite databases containing project index snapshots and caches live outside the source workspace in the platform-appropriate application data/cache directory, keyed by a stable workspace identity.
- JSON is used for interoperability/export and schema-backed contracts, not as the primary internal model.
- RON is for typed configuration, not for storing the entire architecture graph.

## 12. Safety and trust boundaries

The application is a static analyzer. It must not run repository scripts, package managers, build systems, compilers, tests, Git hooks or arbitrary project executables as part of indexing. It may read source, manifests, lock/config files that have an explicitly supported parser, and filesystem metadata.

Do not follow symlinks by default. Enforce a configurable maximum file size. Validate paths and all frontend-originated inputs in Rust. Grant only the Tauri capabilities needed for workspace selection and IPC. Directory selection may require a narrowly scoped dialog capability/plugin; it does not imply granting the WebView arbitrary filesystem access.

## 13. Release acceptance principle

MVP is complete only when a user can open a real workspace, index it without executing project code, inspect both physical and logical project/module views, see source-backed dependencies and unresolved warnings, inspect graph elements, view basic graph analysis, cancel/retry sessions, keep multiple workspace tabs independent and obtain reproducible graph and MVP layout results for the same snapshot/toolchain/configuration.

See [MVP Roadmap](ROADMAP.md) for phase-by-phase acceptance criteria.
