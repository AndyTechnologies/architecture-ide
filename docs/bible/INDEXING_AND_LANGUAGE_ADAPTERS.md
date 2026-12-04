# Indexing Engine & Language Adapters

## 1. Responsibilities

The indexing engine transforms a selected workspace into source-backed domain facts. It performs discovery, safe reading, manifest discovery, parsing, extraction, resolution and graph input production. It does not render UI and does not execute the project.

## 2. Pipeline

```text
Open Workspace
     │
     ▼
Load Global + Project Config
     │
     ▼
Ensure .archide.ignore Exists
     │
     ▼
Discover Workspace / Projects / Manifests
     │
     ▼
Discover and Filter Files (ignore)
     │
     ▼
Capture File Contents + BLAKE3 Hashes
     │
     ▼
Parse in Bounded Rayon Workers (Tree-sitter)
     │
     ▼
Extract Physical + Logical Facts
     │
     ▼
Resolve Supported Imports / Package Dependencies
     │
     ▼
Build Canonical Domain Graph + Warnings
     │
     ▼
Normalize + Validate Snapshot Consistency
     │
     ▼
Persist Snapshot and Publish Projection
```

The implementation may pipeline these stages rather than hold the entire intermediate dataset in memory. Any streaming/batching strategy must preserve deterministic final ordering and bounded resource use.

## 3. Workspace and manifest discovery

### 3.1 Workspace scope

A workspace is the root directory explicitly opened by the user. It is one UI tab and one top-level indexing scope. It can contain multiple projects, packages, manifests and languages.

A project is detected by a manifest adapter or inferred as an unmanaged source project when supported source files exist without a recognized manifest. Detection must not assume one workspace equals one project.

### 3.2 Manifest adapter registry

Manifest discovery is capability-based. Each adapter declares:

- Manifest filename/patterns it recognizes.
- Ecosystem/language identity.
- Whether it can identify a project, package, workspace or dependency set.
- Supported manifest fields and configuration constructs.
- Resolution capabilities it can provide.
- Diagnostics for unsupported or conflicting constructs.

Multiple adapters may operate within the same workspace, including multiple manifests for different ecosystems. Nested manifests must be associated with the correct project/package scope; do not select a single global manifest for the workspace.

### 3.3 MVP manifest/configuration support

| Ecosystem | Inputs | MVP responsibilities |
|---|---|---|
| Rust | `Cargo.toml` files | Detect packages and `[workspace]` members; map local workspace package relationships; recognize declared dependencies and Rust module conventions. |
| JavaScript/TypeScript | `package.json` | Detect packages, package names, dependency declarations and supported workspace declarations. |
| pnpm | `pnpm-workspace.yaml` | Detect workspace package globs and package membership. |
| npm / Yarn workspaces | `package.json` `workspaces` | Detect supported workspace patterns. Yarn-specific features outside this form are warnings/deferred. |
| TypeScript | `tsconfig.json` and referenced configs | Read `baseUrl`, `paths`, supported `extends` and project references for resolution. |
| No manifest | source tree | Create an inferred/unmanaged project; index supported source files without pretending package metadata exists. |

Manifest parsing is static. Do not invoke `cargo metadata`, `npm`, `pnpm`, `yarn`, `tsc`, `rustc` or other project commands during indexing.

The adapter contract must allow new manifests, nested workspaces and packages to be added without changing the core pipeline.

## 4. File discovery and filtering

Use the Rust `ignore` ecosystem for recursive traversal and gitignore-compatible filtering. Discovery may be parallel, but output descriptors must be normalized and sorted before they become canonical snapshot input.

The engine must:

- Respect `.gitignore` and `.ignore`.
- Respect the workspace-level `.archide.ignore`.
- Exclude common generated directories, downloaded dependencies, binary/non-source files and configured custom paths.
- Enforce a configurable maximum file size before reading full content.
- Avoid following symlinks by default.
- Avoid silently treating inaccessible paths as successfully indexed.
- Keep exclusions and unsupported file categories observable in coverage/warnings when relevant.

### 4.1 `.archide.ignore`

If absent, create `<workspace>/.archide.ignore` with a documented, versioned set of sensible defaults (VCS metadata, build outputs, dependency downloads, caches, binaries and generated artifacts). Never overwrite or automatically rewrite an existing file.

A recommended initial default set is:

```gitignore
.git/
node_modules/
target/
dist/
build/
out/
vendor/
.next/
.nuxt/
.turbo/
.cache/
.venv/
venv/
__pycache__/
coverage/
.DS_Store
Thumbs.db
```

Treat these as initial defaults, not immutable exclusions: users may edit the file, and the application must not assume every `vendor/` or `out/` directory is disposable in every project. Binary/non-source detection and the configurable maximum file size remain separate safeguards. Do not blanket-ignore all hidden files because project configuration (for example `.tsconfig`-related files and `.architecture-ide`) may be relevant.

The file becomes user-owned after creation. New application versions must not silently inject new patterns into an existing file. If creation fails (for example, read-only workspace), use the same built-in defaults in memory and report a warning.

The precedence/negation behavior among `.gitignore`, `.ignore`, `.archide.ignore` and app/project custom exclusions must be documented and covered with fixtures. Use the `ignore` crate semantics consistently rather than inventing ad-hoc glob matching. Custom project exclusions are an explicit product setting and must have a documented priority; negation behavior must be tested instead of assumed.

### 4.2 File classification

Do not rely only on file extension. Use extension and known manifest/configuration context to select a parser. Treat ambiguous file types conservatively. Do not attempt to parse arbitrary binary data as source code.

## 5. Reading and memory bounds

Use bounded reading. The discovery stage should emit descriptors, not load all source contents into memory. For each file:

1. Validate path is within the selected workspace and not disallowed by symlink policy.
2. Check metadata and configured maximum size.
3. Read the exact bytes to be analyzed.
4. Compute BLAKE3 over those bytes.
5. Validate text encoding/decoding; record a diagnostic for unreadable or unsupported content.
6. Pass owned/shared source bytes/text to parser workers without unnecessary copies.
7. Release source buffers and syntax trees when their downstream consumers no longer need them.

`Arc<str>`/`Arc<[u8]>` can be used where shared ownership is justified. Do not retain all Tree-sitter trees in memory after extracting the required facts unless incremental parsing later proves that retention beneficial.

## 6. Parsing: Tree-sitter

A parser registry selects grammar and configuration by `LanguageId` and file mode. Each Rayon worker/task owns or exclusively leases a mutable Tree-sitter parser; do not share one mutable parser concurrently.

MVP grammar modes:

- Rust.
- TypeScript.
- TSX.
- JavaScript.
- JSX.

The TypeScript grammar package exposes separate TypeScript and TSX grammar modes; JavaScript parsing must support JSX where selected. Keep file classification and grammar selection explicit.

Tree-sitter error recovery is useful: malformed source can still produce partial syntax facts. Parse errors must be represented as diagnostics/coverage, not silently treated as complete parsing.

Tree-sitter queries and/or structured syntax-tree visitors may extract declarations and imports. Query files must be versioned/tested with the grammar versions they target.

## 7. Extraction boundaries

The MVP extracts facts necessary for project/module levels:

- Project/package/workspace membership from manifests.
- Physical directories and source/config files admitted by policy.
- Logical modules and file-to-module mapping.
- Source imports/re-exports and supported static module references.
- Package/workspace declarations and dependency declarations.
- Source locations and provenance.

Symbol-level declarations (classes, interfaces, functions, methods, variables) may be partially extracted as internal metadata if needed by an adapter, but Symbol Architecture is not an MVP visualization or acceptance requirement. Do not expand scope into a symbol browser.

## 8. Language adapter contract

A language adapter is composed from independently advertised capabilities, not a mandatory monolithic trait that forces every language to implement everything.

Conceptual capability set:

```rust
trait LanguageAdapter {
    fn id(&self) -> LanguageId;
    fn capabilities(&self) -> LanguageCapabilities;
    fn parser(&self) -> &dyn SyntaxParser;
    fn extractor(&self) -> &dyn StructureExtractor;
    fn manifest_adapter(&self) -> Option<&dyn ManifestAdapter>;
    fn resolver(&self) -> Option<&dyn ImportResolver>;
}
```

The exact Rust API may use smaller traits/registries instead of this literal shape. The important invariant is capability composition and no cross-language `match` statement scattered throughout the engine.

Capability examples:

- Syntax parsing.
- Physical/logical module extraction.
- Static import extraction.
- Re-export extraction.
- Relative path resolution.
- Alias resolution.
- Package manifest/workspace discovery.
- Package dependency mapping.
- Source locations.
- Future symbol extraction and semantic resolution.

A future language may implement syntax and imports while leaving aliases/workspaces unsupported. It must report that limitation rather than failing registration or claiming full support.

## 9. MVP dependency resolution scope

### 9.1 General

The product target is Level A plus Level B for the primary languages: retain declared imports/references and resolve common, explicitly supported path/alias/package rules. Level C deep semantic resolution is deferred.

Do not claim complete resolution of dynamic runtime behavior, macro-generated modules, computed import paths or conditional build matrices.

### 9.2 Rust

MVP resolution should cover, within a documented fixture-backed subset:

- Cargo package and workspace membership from manifests.
- Local workspace package dependencies.
- Declared external dependencies and their normalized identities.
- `mod` declarations and conventional module file/folder layouts.
- `#[path = "..."]` where supported by the extractor.
- `use` paths and crate/self/super relationships where statically resolvable.
- Renamed dependency keys where represented in Cargo manifest syntax.

Conditional compilation (`cfg`), macro-generated structure, build-script-generated modules, proc-macro expansion and target-specific resolution must be explicit limitations unless implemented with reliable static evidence. Do not run Cargo or build scripts to discover them.

### 9.3 TypeScript / JavaScript

MVP resolution should cover a fixture-defined subset of:

- Relative imports and exports.
- Supported source extensions and extension substitution (`.ts`, `.tsx`, `.js`, `.jsx`, `.mjs`, `.cjs` as appropriate).
- `index`/directory resolution rules where defined by the selected module mode.
- Static imports, re-exports and literal dynamic imports.
- Static CommonJS `require("...")` where recognized.
- TypeScript `baseUrl` and `paths` aliases.
- Supported `tsconfig` inheritance/project references.
- `package.json` package names, `imports`/`exports` maps and workspace packages where the implementation can resolve them without executing a package manager.
- Package dependencies declared in manifests.

Computed dynamic imports, runtime-generated paths, unsupported conditional export combinations, custom loaders, bundler-specific aliases not described by recognized config and ambiguous candidate sets become warnings.

The exact resolution algorithm and supported conditions must be specified in fixtures and tests. Avoid claiming support simply because a test passes for one trivial relative import.

## 10. Warnings and coverage

Every adapter reports coverage and structured warnings. Distinguish:

- File excluded by policy.
- File too large.
- File unreadable/invalid encoding.
- Parser error/recovery.
- Unsupported syntax/capability.
- Import unresolved.
- Import ambiguous.
- Manifest unsupported/invalid.
- Conflicting project/workspace declarations.
- Snapshot changed during analysis.

The UI provides a warnings area and can navigate to source evidence when available. Unresolved imports do not become guessed `DependsOn` edges.

## 11. Future incremental analysis

The initial implementation performs a complete deterministic indexing pass. It records per-file BLAKE3 hashes so future incremental indexing can compare prior and current inputs.

Only after full-pass graph correctness is established should the engine add persisted cache reuse, dependency-aware invalidation and Tree-sitter incremental parsing. Incremental results must be equivalent to a fresh full pass for the same final snapshot.
