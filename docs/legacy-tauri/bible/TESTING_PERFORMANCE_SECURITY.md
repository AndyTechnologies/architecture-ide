# Testing, Performance & Security

## 1. Quality principle

The test suite is a core product subsystem. A green test suite is necessary but does not prove universal correctness. The engine must explicitly measure coverage, unresolved cases and unsupported language features so a partial analysis cannot masquerade as a complete one.

Do not claim zero false positives/false negatives as an achievable blanket guarantee. The enforceable contract is evidence-backed facts, explicit uncertainty and fixture-backed guarantees for the declared supported scope.

## 2. Test layers

### 2.1 Unit tests

Test small deterministic units:

- Path normalization and canonical identity.
- Ignore/filter rules.
- Manifest parsing and project/package detection.
- Parser registry and grammar selection.
- Tree-sitter extraction queries/visitors.
- Language resolution rules.
- Edge direction and graph normalization.
- Warning classification.
- Layout ranking/routing.
- Config serialization and migrations.
- SQLite repository logic.

### 2.2 Integration tests

Run the actual indexing pipeline against checked-in fixture workspaces. Tests must verify discovered files, projects, packages, nodes, edges, unresolved references and source locations.

Fixture categories:

```text
fixtures/
  rust-single-package/
  rust-workspace-multiple-crates/
  rust-nested-manifests/
  rust-path-attribute/
  ts-project/
  tsx-project/
  js-jsx-project/
  ts-path-aliases/
  ts-project-references/
  js-package-exports/
  pnpm-monorepo/
  npm-yarn-workspaces/
  mixed-language-workspace/
  no-manifest-project/
  nested-multiple-manifests/
  unresolved-imports/
  ambiguous-imports/
  computed-dynamic-imports/
  malformed-source/
  circular-dependencies/
  ignored-files/
  symlink-policy/
  oversized-files/
  snapshot-mutation/
```

Fixtures should be deliberately small and have expected results reviewed independently. Large repositories are performance/integration datasets, not the only correctness fixtures.

### 2.3 Golden tests

Store canonical expected outputs for:

- File inventory (including language and project/package ownership).
- Normalized Architecture Graph.
- Warnings/coverage.
- Graph digest.
- MVP layout coordinates/routes.

Golden updates require review of semantic changes, not automatic snapshot rewriting.

### 2.4 Property and determinism tests

- One worker vs multiple workers.
- Reordered discovery/input collections.
- Repeated process executions.
- Stable IDs under unchanged path/identity.
- Different path/content/config cases.
- No fabricated edges for unresolved imports.
- Snapshot mutation invalidates candidate output.
- Incremental result equals full result (when incremental indexing is implemented).

### 2.5 Frontend tests

- Workspace tabs retain isolated state.
- Switching tabs displays the correct project data.
- Physical/logical and project/module switching requests the correct projection.
- Progress, cancellation, retry and error states.
- Explorer/Canvas/Inspector synchronization.
- Warnings navigation and source evidence display.
- Large projected graph interaction and empty/loading/error states.

### 2.6 End-to-end tests

Run Tauri desktop integration on Linux, macOS and Windows CI where infrastructure permits. At minimum verify workspace selection, indexing lifecycle, graph display, tab isolation and cancellation. Do not infer native desktop correctness solely from jsdom/unit tests.

## 3. Quality gates

Every feature must include tests for normal behavior, boundaries, failure modes and unsupported cases. A phase is not complete because code compiles; its written acceptance criteria must pass.

Suggested frontend checks (adapt to repository scripts):

- `bun run lint`
- `bun run typecheck`
- `bun run test`
- `bun run build`

Rust checks:

- `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check`
- `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings`
- `cargo test --manifest-path src-tauri/Cargo.toml`

Integration:

- `bun tauri dev` and automated/manual desktop smoke tests.

Do not report a check as passed unless it was run and its result recorded.

## 4. Test reliability

- Avoid tests dependent on wall-clock timing, machine load or nondeterministic scheduling.
- Use temporary directories with controlled file trees.
- Avoid shared mutable global state across parallel tests.
- Keep fixture expected outputs stable and reviewable.
- Mock only external boundaries; test parsers/resolvers against real fixture files.
- Prefer semantic assertions over brittle substring checks.
- Use a consistent test seed when randomized/property tests are used and record the seed on failure.
- Separate performance benchmarks from correctness tests.
- Quarantine flaky tests only with an issue, owner and explicit expiry; do not silently retry failures until green.

## 5. Performance and scalability

The intended workload spans small repositories (roughly 100–500 source files), medium repositories (roughly 1,000–5,000 files) and very large repositories (10,000–50,000+ files and potentially repository-scale projects such as the Linux kernel).

These are target workload classes, not established performance guarantees. Define numeric latency and memory budgets only after baseline benchmarks on representative hardware.

Measure separately:

- Discovery duration and number of candidate/ignored files.
- Bytes read and peak resident memory.
- Parse throughput by language and file size distribution.
- Extraction/resolution time.
- Graph node/edge counts and construction time.
- Layout time and output size.
- SQLite commit/query time.
- IPC payload volume and UI rendering time.
- Full reindex and future incremental reindex duration.

Do not use LOC as the only workload measure. Graph size, file count, bytes, language mix and dependency density all matter.

Large repository strategy:

- Bounded file reading and queues.
- Bounded shared Rayon pool.
- Release source buffers/tree objects after extraction where safe.
- Persist batches/verified snapshots.
- Hierarchical graph projections and expand-on-demand.
- Canvas viewport rendering/virtualization.
- Avoid sending entire repositories or ASTs over IPC.

The Linux kernel may be a benchmark/compatibility target, but MVP does not promise that every kernel component is shown simultaneously or that every C/preprocessor/build configuration is understood. v1.0's primary language support remains Rust, TypeScript and JavaScript.

## 6. Security model

- Static analysis only; never execute project code or scripts.
- Do not run package managers, Cargo builds, compilers, tests or Git hooks.
- Do not follow symlinks by default.
- Validate every workspace path and IPC input in Rust.
- Enforce maximum file size and resource limits.
- Avoid path traversal outside the selected workspace unless a future explicit user-approved feature defines the behavior.
- Do not expose raw filesystem access to the WebView.
- Use narrowly scoped Tauri capabilities.
- Add only the directory-picker capability actually needed.
- Keep production CSP restrictive.
- Do not log source contents by default.
- Public IPC errors must not leak internal stack traces or sensitive absolute paths.
- Treat project manifests/configuration as untrusted input; parsers must be bounded and robust.

## 7. Cross-platform compatibility

Supported desktop platforms: Linux, macOS and Windows.

Path handling, case sensitivity, reserved filenames, path separators, symlink behavior, file permissions, file replacement/rename behavior and SQLite location must be tested on all supported platforms. Canonical portable path identity must not assume that the filesystem is case-sensitive.

## 8. Release gate

The MVP release candidate must pass:

1. All unit/integration/golden/property tests for declared support.
2. Determinism tests across worker counts and repeated runs.
3. Source snapshot invalidation tests.
4. Rust/TS/JS core fixtures, including TSX/JSX.
5. Multi-project/workspace manifest fixtures.
6. Unresolved/unsupported warning fixtures.
7. Frontend workspace-tab isolation and indexing lifecycle tests.
8. Cross-platform smoke tests.
9. Benchmarks on small, medium and at least one large real repository.
10. Security tests for path traversal, symlinks, oversized files and hostile manifests.

Release notes must list known language/resolution limitations. No feature may claim full coverage beyond the tested capability matrix.
