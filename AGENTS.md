# AGENTS.md — architecture-ide

## 1. The project

The product is the engine, not the editor: it reads a workspace's source code and derives architecture from evidence —discovery, BLAKE3 hashing of the exact bytes, verified snapshots, content-derived identities, canonical IR, resolution— and projects it as physical and logical views per project and per module. Everything is discovered from the AST and the CST, nothing is guessed, and the engine is local, in Rust, deterministic, with no LLM and no external API. `apps/desktop` (Tauri v2 + React 19) starts the engine's gRPC server and consumes it; it is one consumer among several, and the product boundary does not move.

Six library crates live in `crates/`; the dependency direction is checked by a gate, never assumed:

- `architecture-domain` — business core: canonical graph values, identifiers, the repository contract. No workspace crate, no I/O, no clock; `serde` is its only normal dependency.
- `architecture-ir` — canonical identity kernel: derives node, edge, snapshot, warning and fact ids from primitives-only inputs, and owns the hashing and the canonical encodings. A leaf: no workspace crate.
- `architecture-models` — DTOs and on-disk/JSON shapes at the frontier, above the domain and never the internal model; depends on `domain` and `serde_json`.
- `architecture-application` — use cases and the technical ports, with no concrete adapter, framework or encoding; depends on `domain` only, never on `infrastructure`.
- `architecture-infrastructure` — the adapters that implement those ports (persistence, filesystem, manifests, walker, hashing, indexing); depends on `application`, `domain` and `ir`.
- `architecture-transport-grpc` — the gRPC/gRPC-Web inbound adapter and the proto mapping; depends on `application` and `domain`, never on `infrastructure` or `tauri`.

Determinism is the thesis, not a quality goal: the same bytes and configuration yield the same inventory, the same facts and the same `SnapshotId`; ids are BLAKE3 over exact content; ordering is canonical and comes from `BTreeMap`, never a `HashMap`; an inconsistent snapshot is never published.

Artifacts — documentation, skills, agent definitions — are written in English; `README.md`, `docs/WAY-OF-WORKING.md`, `docs/LAYERS.md` and the conversation stay in Spanish.

The authority order starts at `proto/architecture/v1/*.proto`, the business contract and its single source, and at `docs/rfc/RFC-001-refactor-grpc.md` with `docs/rfc/f0.2/*` for transport, layers and the crate graph; the rest of that order, and how to cite it, is the `authority` skill.

Everything else is a skill, not a rule in this file: §2 routes you to the one that governs what you are about to do, and each skill states what "done" observably means.

## 2. Routing

| If you are going to… | Read | Done when |
| --- | --- | --- |
| declare new work, or start designing or implementing | `ceremony` | the PR states issue #, labels, the `main` hash and the document that governs it |
| take or change an architecture, product or contract decision | `authority` | every touched claim cites its document, or says "none, and why" |
| change a decision, a number or a membership another document already asserts | `claims` | the `grep` for the old assertion is empty, or attributed by group |
| touch any `.md`, `.proto` or contract comment | `verify-documentation` | `python3 scripts/check-docs.py` exits 0 and every claim is classified |
| run any test, build, lint or format | `crate-gates` | the exact commands and their observed result, with `-p` |
| launch a writer, or work in parallel | `worktree` | `git rev-parse` of the worktree is the intended base, after a `fetch` |
| finish: the PR was merged | `clean-repo` | the user answered about the branch, and the state is recorded |
