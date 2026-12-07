# RFC-002 — Baseline test execution record

- **Status:** record of an observed execution. Contains no interpretation, no
  recommendation and no number that is not present in the source log.
- **Source log:** `/tmp/f1-baseline.log` (227 lines, complete: the last section is
  `=== SUMMARY ===` and it ends with `EXIT_LINT=0`)
- **Produced by:** the F1 baseline harness, run outside the repository
- **Related:** `docs/rfc/RFC-002-canonical-ir.md` §3 and
  `docs/rfc/f0.2/BASELINE-AUDIT.md` (the textual count this run confirms)
- **Rule for this document:** every value below is copied from the log. Where a
  command line is *not* printed by the log, the invocation is marked
  **harness-supplied** in the `Invocation source` column instead of being presented
  as log text.

## 1. Repository state at run time

| Field | Value (log section `=== GIT ===`) |
| --- | --- |
| commit | `33bb4eb5b096559fbe32ae9da93c85b2479292ac` |
| branch | `refactor/layered-grpc` |
| tracked modifications | 1 |
| untracked paths | 7 |

The identity of the tracked and untracked paths is **not** in the log. Recorded by
the run harness: the single tracked modification is
`docs/bible/DECISIONS.md` (the F0.2 register row addition) and the seven untracked
paths are the five `docs/bible/decisions/ADR-030..034` files, `docs/rfc/` and
`odd/tasks/refactor-grpc-and-layering.md`. No `.rs`, `Cargo.toml`, `Cargo.lock`,
`.proto` or configuration file was modified.

Workspace shape (`=== WORKSPACE ===`): `root Cargo.toml: absent`. The whole suite
therefore runs as one package from `src-tauri`.

## 2. Toolchain (log section `=== TOOLCHAIN ===`)

| Tool | Reported |
| --- | --- |
| rustc | `1.98.0 (88d9e12ae 2026-08-18)` |
| cargo | `1.98.0 (797e8a9bc 2026-08-05)` |
| bun | `1.4.1+4661e494f`, read from the banner bun printed |

### 2.1 The `bun` version-flag quirk

The log records `error: Invalid Argument '-V'` followed by bun's full usage banner.
This is **not** a failed check: bun rejects `-V`, exits without a version string and
prints the banner, whose first line carries the version. The harness therefore read
`1.4.1+4661e494f` from the banner. The same string appears in the
`=== SUMMARY ===` block, where it is the only `error:` line in the log.

## 3. Commands and results

All seven checks below exited `0`. The log prints a section header per command and an
`EXIT_*` line; it does not print every literal command string, so the invocation
source is recorded per row.

| # | Check | Invocation (source) | Observed output | Exit code |
| --- | --- | --- | --- | --- |
| 1 | Rust tests | `cargo test --no-fail-fast` in `src-tauri` (harness-supplied) | 3 `test result` lines; 119 passed total | `EXIT_TEST=0` |
| 2 | Rust lints | `cargo clippy --all-targets -- -D warnings` (harness-supplied) | one compile of `architecture-ide v0.1.0`, `Finished dev profile [unoptimized + debuginfo] target(s) in 8.57s`, no warning emitted | `EXIT_CLIPPY=0` |
| 3 | Rust formatting | `cargo fmt --all -- --check` (harness-supplied) | no output | `EXIT_FMT=0` |
| 4 | Frontend tests | `bun run test` (harness-supplied), which runs `vitest run` (**log text**) | `Test Files 3 passed (3)`, `Tests 26 passed (26)` | `EXIT_VITEST=0` |
| 5 | Frontend typecheck | `bun run typecheck` (harness-supplied), which runs `tsc --noEmit` (**log text**) | no output | `EXIT_TSC=0` |
| 6 | Frontend lint | `bun run lint` (harness-supplied), which runs `eslint .` (**log text**) | no output | `EXIT_LINT=0` |
| 7 | `bun -V` | `bun -V` (harness-supplied) | `error: Invalid Argument '-V'` plus the usage banner (§2.1) | not an exit-code check; reported in summary as the `error:` line |

## 4. Rust test detail (log section `=== CARGO TEST ===`)

Build output:

```text
   Compiling architecture-ide v0.1.0 (/home/andy/Proyectos/architecture-ide/src-tauri)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 26.84s
```

Three test binaries ran. Per-binary result lines, verbatim counts:

| Binary / target | Result line | Tests executed |
| --- | --- | --- |
| `unittests src/lib.rs` (`architecture_ide_lib-f9ec46cf498e2090`) | `test result: ok. 119 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s` | 119 |
| `unittests src/main.rs` (`architecture_ide-336b0168bbc8d2ef`) | `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s` | 0 |
| `Doc-tests architecture_ide_lib` | `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s` | 0 |

Totals: **119 passed, 0 failed, 0 ignored, 0 measured, 0 filtered out**. The log lists
119 individual `test … ok` lines and no `FAILED` or `failures:` block.

This execution confirms the previously reported textual figure: 119 real Rust tests
(`docs/rfc/f0.2/BASELINE-AUDIT.md` §3 records 120 `#[test]` occurrences minus one
false positive inside a string literal at `walker_tests.rs:24`).

## 5. Frontend test detail (log section `=== FRONTEND VITEST ===`)

```text
 RUN  v5.1.2 /home/andy/Proyectos/architecture-ide

 Test Files  3 passed (3)
      Tests  26 passed (26)
   Start at  11:31:29
   Duration  3.84s (environment 70%, setup 11%, tests 10%, import 5%, transform 3%)
```

Runner version reported: vitest `5.1.2`. Totals: **3 files, 26 tests, 0 failed**.

## 6. Summary block (log section `=== SUMMARY ===`)

The summary re-prints the three Rust result lines, the two vitest totals, the bun
`error:` line and all six exit codes:
`EXIT_TEST=0`, `EXIT_CLIPPY=0`, `EXIT_FMT=0`, `EXIT_VITEST=0`, `EXIT_TSC=0`,
`EXIT_LINT=0`. There is no failing test and no pre-existing failure in this run.

Parent harness reported the whole execution as exit `0` after 55 s wall time; the log
itself prints no total wall-time figure.

## 7. What this run does not establish

Listed so no reader infers more than the log contains:

| Not established | Why |
| --- | --- |
| Per-test durations or a slowest-test list | the log records only per-binary total durations |
| Test coverage percentages | no coverage tool ran |
| A `cargo test` run of a workspace | no root `Cargo.toml` exists; the log records `root Cargo.toml: absent` |
| Any CI result | no CI is invoked by the log and the repository has no CI configuration |
| Behaviour of `cargo clippy`/`cargo fmt` at workspace scope | both ran against the single package in `src-tauri` |
| Identity of the 1 tracked modification and 7 untracked paths | the log prints counts only (§1) |
| Any claim about `target/` artefacts or build cache state | not recorded |
| Release-profile behaviour (`panic = "abort"`, LTO) | only the `test` and `dev` profiles were built |
