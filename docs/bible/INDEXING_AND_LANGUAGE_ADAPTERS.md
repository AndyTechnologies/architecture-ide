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

## 12. Phase 1 implementation (as built)

Sections 2–11 remain the target pipeline. This section records what the Phase 1 code in `src-tauri/src/infrastructure/` actually does today, so later phases do not re-derive it. Parsing, extraction, resolution and graph assembly are **not** part of Phase 1.

### 12.1 Stages actually executed

```text
IndexingCoordinator::run_indexing(session)
  1. WorkspaceIgnore::new(root)          // loads/creates ignore rules
  2. walker::discover_and_classify       // ignore + classify, sorted by relative path
  3. batched read + hash (100 per batch) // shared Rayon pool
  4. SourceSnapshot::new                 // counters + SnapshotId
  5. discover + re-hash -> verify        // consistency gate
  6. session complete (status + snapshot id + timestamp in one write)
```

Session status during the run: `Discovering` → `Hashing` → `Verifying` → `Completed`, or `Failed` when verification rejects the candidate. `Parsing`, `Extracting`, `Resolving` and `BuildingGraph` exist as `IndexingStatus` variants but are not entered.

### 12.2 Ignore precedence as implemented

`infrastructure::ignore::WorkspaceIgnore` compiles four independent matchers, each rooted at the workspace root:

1. `<workspace>/.gitignore` (`Gitignore::new`)
2. `<workspace>/.ignore` (`Gitignore::new`)
3. `<workspace>/.archide.ignore` (loaded, created first if absent)
4. custom `IndexingConfig::custom_ignore_patterns` (`GitignoreBuilder::new(workspace_root)`)

Semantics:

- A path is excluded when **any** matcher reports `is_ignore()`. There is no layered "later file wins" rule.
- Within a single file, negation follows the `ignore` crate's gitignore semantics (the last matching pattern decides). Because the four matchers are OR-ed, a negation in `.gitignore` cannot re-include a path excluded by `.archide.ignore`.
- Every ancestor directory of a candidate is also tested as a directory, so a directory pattern such as `/build` excludes the files below it. This check exists because the per-file matcher alone does not walk into nested paths.
- Custom patterns are real gitignore patterns rooted at the workspace, never substring matches.
- Negation is **not** covered by a test and no fixture contains a negated rule.

Walker configuration (`walker::discover_and_classify`): `follow_links(config.follow_symlinks)` (default `false`), `hidden(false)`, `git_ignore(true)`, `git_global(false)`, `git_exclude(true)`; results are sorted by workspace-relative path before they become canonical input. An entry whose metadata cannot be read is kept as `Unreadable` with its reason, not skipped; exclusions, unfollowed symlinks and walker read errors are reported as diagnostics that the coordinator turns into `AnalysisWarning`s.

### 12.3 `.archide.ignore` creation semantics

- Created once with `OpenOptions::create_new(true)`; an existing file is never opened for writing, so user content stays byte-for-byte identical.
- `AlreadyExists` is treated as success (another session created it first); any other failure becomes `AppError::Internal` — there is no in-memory fallback yet.
- Content: `domain::workspace::DEFAULT_ARCHIDE_IGNORE`, workspace-root anchored (`/target`, `/build`, `/dist`, `/out`, `/node_modules`, `/.pnpm-store`, `/.yarn/cache`, `/.idea`, `/.vscode`, `/coverage`, `/.nyc_output`, `/logs`, `/Cargo.lock`), plus `*.o`, `*.so`, `*.dylib`, `*.dll`, `/*.swp`, `*.swo`, `*~`, `*.log`, `*.generated.rs`, `.DS_Store`, `Thumbs.db`.
- The file itself is discovered like any other entry: classification `IgnoreConfiguration`, admitted.

Divergences from §4.1 worth tracking: the generated set ignores `/Cargo.lock`, contains no `.git/` entry, and `hidden(false)` means hidden entries are walked — so VCS metadata under `.git/` is not excluded by the defaults.

### 12.4 Classification table (implemented order)

`walker::classify_file` checks in this order and stops at the first match:

| Order | Result | Rule |
|---|---|---|
| 0 | `Oversized` | applied by the walker before classification when `size > max_file_size` |
| 1 | `Manifest` | `Cargo.toml`, `package.json`, `pnpm-workspace.yaml`, `tsconfig.json`, `Cargo.lock`, `pnpm-lock.yaml`, `yarn.lock`, `package-lock.json` |
| 2 | `IgnoreConfiguration` | `.gitignore`, `.ignore`, `.archide.ignore` |
| 3 | `ProjectConfiguration` | other `.toml`, `.json`, `.yaml`, `.yml` |
| 4 | `SourceCode` | extension in the recognized source-extension list |
| 5 | `Binary` | content is not valid UTF-8 (the file is read in full, which is already bounded by `max_file_size`) |
| 6 | `OtherText` | everything else |

`Unreadable` is assigned in two places. `walker::probe_entry` classifies an entry whose metadata cannot be read as `Unreadable`, keeping the entry in the inventory with `size` 0 and the failure in `reason` instead of returning an error. `walker::classify_file` classifies a file whose content cannot be read as `Unreadable` with the read error as its reason. `Unreadable` is not admitted, so it is never read or hashed.

A file that was admitted but whose bounded read fails is recorded by `indexing_coordinator::snapshot_entry` with classification `Unreadable`, `admitted: false`, `parsed: false`, a zero `content_hash` and a `skip_reason` naming the read error. The zero hash is therefore always paired with `admitted: false` and a reason, never presented as verified content. `Unsupported` is declared by the enum and is not assigned in Phase 1.

### 12.5 Bounded read policy

`filesystem::read_file_bounded(path, max_size)`:

1. open the file and check `metadata.len()` against `max_size`; over the limit is an error, never a partial read;
2. read at most `max_size` bytes through `BufReader::new(file.take(max_size as u64))`;
3. re-check the resulting length, so a file that grew between the metadata check and the read is still rejected.

`walker::read_and_hash_parallel` refuses to read anything that is not admitted and returns the reason instead. `hashing::hash_file` applies the same bound in the verification pass. A file that fails either path becomes an entry with `admitted = false`, `content_hash = [0; 32]` (a placeholder) and a structured `skip_reason`.

### 12.6 Adapter coverage vs the Phase 2 boundary

| Input | Phase 1 (implemented) | Deferred to Phase 2 |
|---|---|---|
| `Cargo.toml` | project detection (`CargoWorkspace` when `[workspace]` exists, downgraded to `CargoPackage` when a root `[package]` exists), one package with name/version, `rust` language hint | member glob expansion into per-member projects, dependency extraction, `mod`/`use` mapping |
| `package.json` | project detection (workspace when `workspaces` exists), one package with name/version, `javascript`/`typescript` languages | `workspaces` pattern expansion, dependency extraction, `exports`/`imports` maps, resolution |
| `pnpm-workspace.yaml` | reads the file and emits one `PnpmWorkspace` project; the `packages` entries are recorded as declared inputs in `Project::manifest_inputs.workspace_patterns`, verbatim and in declaration order, `!`-negations included | glob expansion of the declared member patterns, package membership, negation application |
| `tsconfig.json` | emits one `TypeScriptProject` when the JSON parses; `extends`, `references[].path`, `compilerOptions.baseUrl` and the `compilerOptions.paths` keys are recorded as declared inputs (`extends`, `references`, `base_url`, `path_aliases`; the keys are sorted because JSON object order is not deterministic) | alias/path resolution, tsconfig inheritance resolution, project-reference resolution, compiler execution |
| any manifest | `extract_dependencies` returns `Vec::new()` for all four adapters | dependency evidence for `DependsOn` |

Declared inputs live in the typed `domain::ManifestInputs` carried by `Project::manifest_inputs` and are mirrored by `ManifestInputsDTO` (`src-tauri/src/models/mod.rs`) for IPC.

Adapters return `Vec<Project>`/`Vec<Package>` rather than `Result`, so a malformed manifest produces no projects and cannot abort the other adapters or the walk. Manifest discovery runs with all git filters disabled (`git_ignore(false)`, `git_global(false)`, `git_exclude(false)`), so a manifest inside an ignored directory is still detected; symlinks are not followed and duplicates are removed by canonical path.

