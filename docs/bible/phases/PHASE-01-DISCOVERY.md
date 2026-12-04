# Phase 01 — Workspace Discovery & Indexing Foundation

**Goal:** discover a workspace, projects, packages, manifests and admitted files safely and reproducibly; coordinate concurrent sessions.

## Dependencies

Phase 00 accepted domain IDs, canonical paths, warning model, session API and resource-limit policy.

## Scope

1. Workspace open identity and project root validation.
2. Manifest discovery registry supporting multiple/nested manifests.
3. Rust `Cargo.toml` workspace/package detection.
4. JavaScript/TypeScript `package.json` and workspace detection.
5. pnpm workspace file support and supported npm/Yarn `workspaces` syntax.
6. TypeScript config discovery (`tsconfig.json`, `extends`, project references) as discovery inputs.
7. Inferred projects where no supported manifest exists.
8. `.gitignore`, `.ignore`, `.archide.ignore` and custom filter handling.
9. Generate `.archide.ignore` only when absent; never overwrite.
10. File classification, max-size guard, symlink policy and bounded reads.
11. BLAKE3 hashes of exact bytes read.
12. Shared bounded Rayon pool and isolated workspace indexing sessions.
13. Progress, cooperative cancellation and retry after cancellation.
14. Final source inventory verification before candidate publication.

## Required fixtures

Single Rust package, Cargo workspace with multiple crates, nested manifests, JS package, pnpm workspace, npm/Yarn workspace patterns, mixed language/multiple manifests, no manifest, ignored files, negated rules, symlink, unreadable path, too-large file, workspace mutation and two concurrent workspaces.

## Acceptance criteria

- Multiple independent manifest adapters can contribute to one workspace model.
- Nested manifests are associated with the correct project/package scope.
- A workspace without manifests remains indexable as inferred/unmanaged source.
- `.archide.ignore` defaults are deterministic and generated once; existing content remains byte-for-byte unchanged.
- Ignore precedence is explicit and fixture-tested.
- Symlinks are not followed by default.
- Oversized/unreadable files produce structured warnings and do not crash unrelated processing.
- Hashes match the exact source bytes later parsed.
- Two workspaces can index concurrently without cross-session state leakage.
- Cancelled work is not published as a completed snapshot; retry creates a new session.
- Final inventory/hash verification detects modifications and prevents candidate publication.
