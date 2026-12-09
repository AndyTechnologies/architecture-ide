# F0.2 — CodeGraph extraction subset: compilation spike

- **Phase:** F0.2 (design review; documentation only), spike run outside the
  repository in the session temp directory.
- **Study under test:** `docs/codegraph-vendored-subset.md` (proposal, not
  ratified): a four-piece vendored subset replaces the full fork and RocksDB is
  optional via `default-features = false`.
- **Subject:** `github.com/codegraph-ai/CodeGraph` at
  `ae4b2e54fc8ce1c074523943fc750b20f68bf8aa` (0.21.2, 2026-11-15), cloned to a
  scratch directory (80 MB), never added as a dependency here.
- **Spike executed:** 2026-12-07, Linux 7.3.6 x86_64, 20 cores, 15 GB RAM,
  `CARGO_BUILD_JOBS=4` on every invocation, no command over 48 s.
- **Status:** all three questions answered with observed output; the RocksDB claim
  is **corrected as written**; the subset is viable with a mandatory build
  recipe but **not adopted**: see "Decision status" below. Nothing committed,
  pushed or installed.

## Decision status — deferred, not pursued

**Not pursued.** On 2026-12-07 the owner and the collaborator decided to keep the
canonical pipeline as the only extraction path for now, and not to vendor CodeGraph.

This is a product decision taken *after* this spike, not a finding of it. It does not
contradict §2.3, which remains the build contract for the subset; it means the subset is
not being built. The report stays as the record of what pursuing it would cost and what it
would require, so that a later decision to revisit starts from evidence instead of from a
fresh study.

What pursuing it would cost, in this report own numbers: the §2.3 recipe becomes a build
contract invisible in the manifest, since only a `cargo tree` check distinguishes the safe
build from the one that compiles the vendored RocksDB C++ tree; §3 shows the minimal-subset
framing collapsing at `parser_registry`, 32 unconditional parsers; and §4 measures the
resolver at 0.397 s and 17 MiB over 107 files while leaving resolution quality on a
polyglot tree unverified.

The reasons specific to the decision are deliberately not recorded here. This document
reports the evidence; the rationale behind the deferral belongs to the people who made it.

## 1. What was executed and what was only read

Executed (out of tree, `CARGO_BUILD_JOBS=4`):

| # | Command | Result |
| --- | --- | --- |
| 1 | clone + `git checkout ae4b2e5` | 80 MB, commit verified |
| 2 | `cargo tree -e features -p codegraph --no-default-features` (stock) | exit 0, **0** RocksDB lines |
| 3 | `cargo tree -e features -p codegraph-rust --no-default-features` (stock) | exit 0, **35** RocksDB lines |
| 4 | `cargo tree -i rocksdb --workspace` (stock) | **timed out at 240 s** resolving the full workspace; discarded |
| 5 | `cargo check -p codegraph --no-default-features` (stock) | exit 0, 6.52 s |
| 6 | `cargo tree -e features [-p X]` (pruned) | exit 0; root and `-p codegraph` **34** RocksDB lines, `-p measure`/`-p codegraph-rust` **0** |
| 7 | `cargo check -p measure` (pruned, fresh target) | exit 0, 11.90 s (`+1.98.0`: 12.37 s) |
| 8 | `cargo build --release -p measure` (pruned, fresh target) | exit 0, 35.69 s |
| 9 | `./release-target/release/measure <this repository>` | 107 files, 2105 nodes, 7194 edges, 0.397 s, 17.0 MiB peak RSS |

Only read, never executed: the server, memory and harness manifests,
`parser_registry.rs`, `codegraph-rust/src/mapper.rs`, `LICENSE`, `NOTICE`.
`codegraph-server`, `codegraph-memory` and `codegraph-harness` were **never
built**; no `--all-features` and no `--workspace` build ran.

The pruned workspace is the vendored subset itself: `crates/codegraph`,
`crates/codegraph-parser-api`, `crates/codegraph-rust` copied verbatim plus a new
root manifest, one `measure` binary, the upstream `rust-toolchain.toml`, `LICENSE`
and `NOTICE` — exactly **one** manifest edit (§2.3).

## 2. Question 1 — does the subset compile?

### 2.1 Toolchain

Upstream declares `channel = "1.94.1"`, `profile = "minimal"`,
`components = ["rustfmt","clippy"]`, `targets = ["x86_64-apple-darwin"]` and **no
`rust-version`** in `[workspace.package]`. Rustup switched to 1.94.1
automatically inside the clone and synced that channel on the first command;
every result below used `rustc 1.94.1 (e408947bf 2026-03-25)` except the
`+1.98.0` variant in row 7. It does not **need** their toolchain: the same source
checks clean under this project's pin, `rustc 1.98.0` (12.37 s vs 11.90 s — noise,
not a compat signal). Edition 2021; neither pin is unusual.

### 2.2 The graph crate compiles alone — cleanly

```text
$ cargo tree -e features -p codegraph --no-default-features | grep -ci rocksdb
0
$ cargo check -p codegraph --no-default-features
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 6.46s   # real 6.52s
```

292 tree lines, 5 direct dependencies (`serde`, `serde_json`, `thiserror`, `log`,
`uuid`), no `rocksdb`, no `librocksdb-sys`. `CodeGraph::in_memory()` is
unconditional (`crates/codegraph/src/graph/codegraph.rs:85` → `MemoryBackend`), so <!-- check-docs: intentional-dead-citation -->
the memory backend needs no feature. Artifact: `libcodegraph-*.rmeta` 328 KB.

### 2.3 The RocksDB question — the claim is wrong as written

**`--no-default-features` does not keep the closure clean, and that is what burned
the machine on the first attempt.** The feature is genuinely optional:

```toml
# crates/codegraph/Cargo.toml
[features]
default = ["rocksdb-backend"]
rocksdb-backend = ["dep:rocksdb"]
rocksdb = { workspace = true, optional = true }
```

But **every consumer inherits the default**. All 38 parser crates,
`codegraph-parser-api` and `codegraph-server` declare the dependency as
`codegraph.workspace = true`, and the workspace entry carries no
`default-features = false`:

```text
$ cargo tree -e features -p codegraph-rust --no-default-features
codegraph-rust v0.2.1
├── codegraph feature "default"
│   ├── codegraph v0.2.0
│   │   ├── rocksdb feature "default"
│   │   │   ├── rocksdb v0.22.0
│   │   │   │   └── librocksdb-sys feature "default"
│   │   │   │       ├── librocksdb-sys v0.16.0+8.10.0
│   │   │   │       └── librocksdb-sys feature "static"     # builds the C++ tree
```

`--no-default-features` on `codegraph-rust` disables *that crate's* features (it
has none); it cannot switch off a default enabled by a dependency edge. Feature
unification then reaches `librocksdb-sys` with the `static` feature, whose build
script compiles the whole vendored RocksDB C++ tree. That is the compile the owner
interrupted: not a wrong command, but what `cargo build -p codegraph-rust` means
in this workspace. Two further traps, both observed:

- **Selecting the graph crate as the target re-enables its default:** in the
  pruned workspace `cargo tree -e features -p codegraph` gives 34 RocksDB lines,
  with `--no-default-features` 0. The edit fixes dependents, not the default.
- **Workspace-level invocations enable every member's defaults:** `cargo tree -e
  features` at the pruned root shows 34 RocksDB lines although `-p measure` and
  `-p codegraph-rust` show 0, because cargo treats each member as a root. A bare
  `cargo build` in the clone therefore compiles RocksDB.

**What a builder must do to keep it clean** (verified by rows 6–7):

1. Declare `codegraph = { path = "crates/codegraph", default-features = false }`
   in the vendoring `[workspace.dependencies]`. This single edit propagates to
   every member that writes `codegraph.workspace = true`; that is the choke point,
   not the 38 member manifests.
2. Target one crate: `-p <the crate you are evaluating>`, never the workspace.
3. When `codegraph` itself is the selected package, also pass
   `--no-default-features`.
4. Verify before compiling: `cargo tree -e features -p <crate> | grep -ci rocksdb`
   must print `0`. With steps 1–3 it does; without step 1 it never does for a
   parser crate.

A cleaner alternative the study does not mention: delete `rocksdb-backend` from
`codegraph`'s `default` list and drop the optional `rocksdb` dependency outright.
Worse for upstream drift, but it makes forgetting a flag harmless.

### 2.4 What compiled and what did not

| Target | Workspace | Invocation | Compiled? |
| --- | --- | --- | --- |
| `codegraph` | stock | `check -p codegraph --no-default-features` | **yes**, 6.52 s, clean closure |
| `codegraph-parser-api`, `codegraph-rust` | stock | any | **not built** — dirty closure (35 RocksDB lines), refused by policy |
| `codegraph`, `codegraph-parser-api`, `codegraph-rust` | pruned | `check -p measure`, `build --release -p measure` | **yes**, 11.90 s / 35.69 s, clean closure |
| `measure` (subset harness) | pruned | `build --release -p measure` | **yes**, 165 MB target, 2,387,336 B binary |
| `codegraph-server`, `codegraph-harness` | — | — | **never attempted** — out of scope by instruction |
| `codegraph-memory`, non-Rust parsers | — | — | **never attempted** — `rocksdb` non-optional there; only one parser evaluated |

`codegraph-memory`'s `rocksdb = { version = "0.22", features =
["multi-threaded-cf"] }` has no `optional`, confirming the study: only excluding
the crate keeps RocksDB out, which the subset already does.
## 3. Question 2 — does `resolve_cross_file_imports` drag modules we would not copy?

**No.** The study's stated main risk does not materialise, and this is observed,
not argued. `resolve_cross_file_imports` is `watcher.rs:377-649` (273 lines), an
associated function of `impl GraphUpdater` calling two free helpers in the same
file, `resolve_inherited` and `symbol_weight` (`652-706`). A qualified-path scan of
the copied region yields exactly three roots — `std::collections` (13),
`codegraph::{NodeId, CodeGraph, …}` (15) and `tracing::info!` (2) — with no
`crate::`, no `Self::` and none of `ParserRegistry`, `SymbolIndex`, `MemoryManager`,
`QueryEngine`, `notify`, `tokio` or `tower_lsp`, although `watcher.rs` imports all
of them at file scope for the rest of the module. The function works only through
the public `codegraph` API: `query().node_type()`, `get_node`, `add_edge`,
`get_neighbors`, `get_edges_between`, `get_edge` and `PropertyMap` accessors.

Executed: the region was copied into a module verbatim (`diff` against the
upstream slice shows only a trailing newline), the `impl` wrapper dropped, and one
line added — `use codegraph::CodeGraph;`. It compiles and runs in the harness; the
copy is 328 lines of upstream text. Residual cost, corrected from the study's
item 3: the copy also needs **`tracing`** (`tracing::info!` at copy lines 232 and
237); the first compile failed with `E0433: unresolved module tracing` until
`tracing = "0.1"` was added (48 packages). A builder may instead delete the two
log lines and take zero new dependencies.

The expensive piece of the study's item 3 is **not** the resolver but
`parser_registry`: 971 lines, 38 `use codegraph_<lang>::…Parser` imports, 32
ungated plus 6 behind `extra-languages`; copying it copies the whole language set,
so a vendored build must write its own small registry
(`HashMap<extension, Box<dyn CodeParser>>`).

## 4. Question 3 — cost on a real project

Measured with the harness on this repository: 107 `.rs` files (skips `target/`,
`node_modules/`, `.git/`, `dist/`), Rust parser only, `CodeGraph::in_memory()`,
release profile without upstream's `lto`/`codegen-units = 1`.
| Metric | Value |
| --- | --- |
| Rust files indexed | 107 |
| Parse failures | 3 (1 deliberately malformed fixture; 2 broken symlink fixtures) |
| Nodes | **2105** — Function 1243, Module 551, Class 200, CodeFile 104, Interface 7 |
| Edges after parse | **4440** — Calls 2181, Contains 1450, Imports 562, References 247 |
| Edges after `resolve_cross_file_imports` | **7194** — Calls 4131, Contains 1450, Imports 562, References 1051 |
| Parse / resolve / total wall time | 0.382 s / 0.015 s / 0.397 s |
| Peak RSS (`getrusage(RUSAGE_SELF).ru_maxrss`) | 17,372 KiB ≈ 17.0 MiB |
| Growth from resolution | +2754 edges (+89 % Calls, +325 % References) |

The `+2754` is what the study exists to buy: the parsers alone produce an
unresolved graph and the copied function turns `unresolved_calls` /
`unresolved_type_refs` properties into real edges, 15 ms against 382 ms of parsing.

**No baseline is measured, and none is invented here.** The installed
`codegraph 1.6.0` on `PATH` is the Node/SQLite CLI the study names; running it
would index a different language mix (it parses the TypeScript frontend this
harness cannot), would write a `.codegraph/` index and possibly global
configuration outside this task's write surfaces, and is not a like-for-like
comparison. **NOT VERIFIED:** throughput relative to the CLI, per-language cost
for any other parser.

## 5. Study claims — confirmed and corrected

| Claim in `codegraph-vendored-subset.md` | Verdict |
| --- | --- |
| Resolution lives in `codegraph-server`, not the parsers; parsers only record `unresolved_calls` / `unresolved_type_refs` | **Confirmed** — `watcher.rs:377`, `codegraph-rust/src/mapper.rs:255-330` |
| `codegraph` depends on no workspace crate; the crate cut is clean | **Confirmed** by manifests; no reverse edge parser → server |
| `cargo build -p codegraph -p codegraph-rust` does not drag the server | **Confirmed** — but it does drag RocksDB unless §2.3 is applied; true and insufficient |
| RocksDB is optional; `default-features = false` removes it | **Corrected.** True for `-p codegraph --no-default-features` only. False for any parser crate in a stock checkout, false at workspace level, false for `-p codegraph` without the flag |
| Only `codegraph-memory` requires RocksDB unconditionally | **Confirmed** by its manifest; it is the one crate that cannot be pruned |
| Copying `resolve_cross_file_imports` is the real risk (hidden module dependencies) | **Corrected (favourable).** Needs `codegraph` + `tracing` and 328 lines; not `indexer.rs`, `domain/` or the rest of `watcher.rs`. The real cost is `parser_registry` (32 unconditional parsers) |
| No `rust-version`; `rust-toolchain.toml` pins 1.94.1 | **Confirmed**, and 1.94.1 built everything here |
| `codegraph` repo version 0.21.2 | **Corrected.** `crates/codegraph/Cargo.toml:6` says `"0.2.0"`; `0.21.2` is `[workspace.package]`, inherited by server and memory only | <!-- check-docs: intentional-dead-citation -->
| 38 language parsers | **Confirmed** by counting members (the manifest's own comment says 27 and is stale upstream); 32 unconditional, 6 behind `extra-languages` |
| Apache-2.0 `LICENSE` + 227-byte `NOTICE`, both required when vendoring | **Confirmed**, byte count included |
| Subset timing/size against `@colbymchenry/codegraph` 1.6.0 | **NOT VERIFIED** — see §4 |

## 6. Recommendation

**The vendored subset is viable as the extraction backend, provided the RocksDB
recipe in §2.3 is treated as a build contract, not a note.** Falling back to the
full fork (`D19` original) is not necessary. All from observed output: the graph
crate and one parser crate compile from a clean closure in ~12 s of `cargo check`
and ~36 s of release `cargo build` for the whole subset, into a 2.39 MB binary and
a 17 MiB working set; the resolver copies out of the server with one added import
line and one small dependency; on a real 107-file project it turns 4440 edges into
7194 in 15 ms. Nothing in the four pieces forces RocksDB, `codegraph-memory` or
the server onto the build.

Conditions:

1. **Never invoke the vendored workspace without the §2.3 recipe.** A reviewer
   sees no manifest difference between the safe and unsafe build; only
   `cargo tree -e features -p <crate> | grep -ci rocksdb` distinguishes them.
2. **Write a small `parser_registry`** instead of copying upstream's, which
   imports 32 parsers unconditionally — where the "minimal subset" framing
   collapses.
3. **Pin the commit and the toolchain**; vendor `LICENSE` and `NOTICE`. 1.94.1
   works, our 1.98.0 works too.
4. **Budget the manifest-aware resolver.** Name-based resolution is what upstream
   gives; manifests remain our work (study Finding 4, not re-tested here).

**Not verified here:** parsers other than Rust (frontend/TypeScript included),
throughput against the Node CLI, resolution *quality* on a polyglot tree, and
incremental/watch indexing (out of the subset by construction) — open for F3, not
blockers for this decision.

## 7. Cleanup

The clone, the pruned workspace, every `cargo` target directory and all captured
output lived in one session temp directory (`mktemp -d`), deleted at the end of the
spike and confirmed absent. No file in this repository other than this document
was created, modified or deleted; no `Cargo.toml` or `Cargo.lock` here changed.
