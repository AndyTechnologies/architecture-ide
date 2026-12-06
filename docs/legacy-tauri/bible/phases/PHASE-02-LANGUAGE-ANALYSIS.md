# Phase 02 — Language Parsing, Extraction & Resolution

**Goal:** turn captured Rust/TypeScript/JavaScript source into typed, evidence-backed physical and logical facts.

## Dependencies

Phase 01 provides stable source inputs, project/package boundaries, hashes and session management.

## Scope

- Tree-sitter registry and explicit grammar modes for Rust, TypeScript, TSX, JavaScript and JSX.
- Capability descriptors for parser, extractor, imports, re-exports, manifests and resolvers.
- Physical directory/file facts.
- Logical project/package/module and file-to-module mapping.
- Rust Cargo/package/module/import extraction and supported static resolution.
- JS/TS manifest/config extraction and supported static import/alias/path/package resolution.
- Source locations and content-hash provenance.
- Structured warnings for parse failures, unsupported syntax, unresolved/ambiguous references and incomplete configuration.

## Non-goals

- Full compiler/type-checker semantics.
- Macro expansion, build-script execution, custom loaders or runtime import resolution.
- Computed dynamic import resolution.
- Full Symbol Architecture visualization.

## Acceptance criteria

- Each declared MVP grammar mode has real fixture coverage, including TSX/JSX.
- Every extracted fact points to its source input or manifest/config evidence.
- Relative paths, supported aliases, workspace packages, re-exports and declared package dependencies pass exact tests.
- Unsupported or ambiguous cases create warnings and never fabricated confirmed dependency edges.
- Malformed files yield partial parse diagnostics while other files continue.
- The same captured bytes and adapter versions produce identical extraction output.
- Capability reporting accurately states what each adapter does and does not support.
