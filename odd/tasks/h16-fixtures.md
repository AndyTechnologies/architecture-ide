# H16 — `tests/fixtures/` inventory, before any deletion

Issue #30 (H16). Branch `chore/h16-fixtures`, base `2c3e1f2`. Eleven directories under
`tests/fixtures/`, tracked by commit `3917004` ("add 11 Phase 1 test fixtures").

**This run classifies and deletes nothing.** Deletion is the one change in H16 that a
reviewer cannot reconstruct from a diff — `git revert` only helps if someone noticed what
was inside the directory — so the inventory comes first and the owner reads it.

Verdicts used, and nothing else:

- **DELETE** — nothing needs it: superseded, trivially reproducible inline, or duplicate.
- **KEEP, consumer due** — a document or slice of the authorised plan names the shape.
- **NEEDS A TEST NOW** — nothing planned covers it, the behaviour is real, and the fix is
  a test, not a deletion.

## 1. Two corrections to the premise, before the table

### 1.1 No directory is read by a test — not even `symlinks`

The issue says "11 fixtures sin ningún consumidor en Rust"; that is accurate. A narrower
claim, that `symlinks` is consumed, is not. The whole consumer set of `tests/fixtures/` in
`crates/`, `apps/` and `src/` is:

```bash
grep -rn --exclude-dir={.git,target,node_modules,vendor} 'tests/fixtures' crates apps src
crates/architecture-ir/tests/fact_set.rs:410:        include_str!("fixtures/fact-set.golden.hex").trim()
crates/architecture-ir/tests/fact_set.rs:492:/// into `tests/fixtures/fact-set.golden.hex`. The golden file is regenerated from the
```

Both hits name `crates/architecture-ir/tests/fixtures/fact-set.golden.hex`, a different
directory — the first reads it through `include_str!`, the second is a comment about it.
Every hit for the word `symlinks` outside `tests/fixtures/` is the `follow_symlinks` option
or a comment about it:

```bash
grep -rn --exclude-dir={.git,target,node_modules,vendor} 'symlinks' crates apps src | wc -l
# 21, of which 18 are the follow_symlinks field and 3 are doc comments about it
```

So H16 is not "ten fixtures need a verdict and one is fine". It is eleven, including the
one the task believed was consumed. `docs/bible/PHASE-01-IMPLEMENTATION-REPORT.md:203`
already said so in the record: all eleven "are **not** read by any Rust test" — every Rust
test builds its own workspace in a `tempfile::TempDir`.

### 1.2 `malformed-source` is cited, but it is not what disqualified `syn`

`docs/rfc/rfc-003/PARSER-EVIDENCE.md` does cite it — §3 names it as the corpus' only parse
failure (`PARSER-EVIDENCE.md:71-72`). What carried the `syn` verdict, though, is not that
file:

- The reason `syn` was disqualified is RFC-003 §7's requirement: a parser that returns a
  tree with byte-ranged holes for source that does not compile.
- That requirement was decided by `PARSER-EVIDENCE.md` §7, on a **five-item snippet written
  verbatim into the document** (`fn a() {}` … `impl S { fn c(&self) {} }`), in addition to
  the corpus, precisely because "the corpus itself contains only one unparseable file, and
  an `Err` on that file is a single data point".
- `tests/fixtures/malformed-source/src/malformed.rs` is that one data point: 110 of 111
  files parsed, and the file `syn` refused (`PARSER-EVIDENCE.md` §6).

Deleting the fixture therefore does not delete the proof of the decision: the deciding
input is reproduced inside the evidence document itself. It does delete the only *corpus*
member that shows `syn` returning `Err` on real checked-in source, and the only
project-shaped tree that could exercise "malformed files do not abort indexing of
unrelated files" end to end. That distinction — a citation, not the load-bearing artifact —
is what decides the verdict below: it keeps, for the reason in §3, not because §7 depends on
it.

## 2. The inventory

| Fixture | Files | Lines | What it contains | Who would need it | Verdict |
| --- | --- | --- | --- | --- | --- |
| `basic-project` | 3 | 37 | One Cargo library package: `Cargo.toml`, `src/lib.rs` with `hello()` and `utils::add()`, README | No one. This is the shape every inline helper already builds | **DELETE** |
| `ignored-files` | 4 | 53 | `Cargo.toml`, a six-pattern `.gitignore` (`/target`, `*.o`, `.idea`, `.vscode`, `local-config.toml`, `test-output/`), `src/lib.rs`, README | The open Phase 1 criterion "ignore precedence is explicit and fixture-tested" names this fixture by path | **NEEDS A TEST NOW** |
| `javascript-project` | 4 | 82 | npm/CommonJS package: `package.json` with `lodash`, `axios`, `jest`; two `require()` modules with `module.exports` | ROADMAP §5 Phase 2b names the JavaScript grammar; this is the only JavaScript-only tree in the suite | **KEEP, consumer due** |
| `malformed-source` | 4 | 52 | One valid Rust file and one that does not parse (unclosed brace, unclosed string) in the same package | RFC-003 names "the malformed fixture" in three requirements; ROADMAP Phase 2a acceptance | **KEEP, consumer due** |
| `mixed-language-project` | 8 | 165 | Cargo package at the root plus `client/`: Vite + React TSX app, `tsconfig.json` with a project reference, `tsconfig.node.json` | ROADMAP §5 Phase 2b acceptance is "mixed-language and mixed-manifest workspaces work" | **KEEP, consumer due** |
| `multiple-manifests` | 7 | 97 | Three sibling Cargo packages (`service-a`, `service-b`, `shared`), root has no workspace manifest, path dependencies into `shared` | The open Phase 1 criterion on associating nested/multiple manifests with the correct project scope | **NEEDS A TEST NOW** |
| `nested-projects` | 6 | 45 | Workspace root with `members = ["outer/*"]` and two packages two levels down, `outer/inner` and `outer/another` | Same open Phase 1 criterion: nested manifest attribution | **NEEDS A TEST NOW** |
| `no-manifest-project` | 3 | 38 | Two Rust source files, no manifest of any kind | No one. Inferred-project discovery is already pinned inline | **DELETE** |
| `rust-workspace` | 8 | 103 | Cargo workspace, `members = ["crates/*"]`, `[workspace.dependencies]`, three crates with `core`/`bin` targets and cross-crate path dependencies (`use core::Config`) | ROADMAP §5 Phase 2a acceptance "per-language fixtures pass exact expected extraction/resolution outputs"; Rust is 2a's only language | **KEEP, consumer due** |
| `symlinks` | 5 | 36 | Directory symlink `linked_src -> src`, plus `src/symlink_to_lib.rs`, a file symlink whose target does not resolve | No one. Both symlink policies are already tested with real links built inline; the committed link is broken | **DELETE** |
| `typescript-monorepo` | 12 | 177 | pnpm workspaces (`workspaces: ["packages/*"]`), TS project references, three packages (`core`, `ui`, `api`) with `workspace:*` dependencies | ROADMAP §5 Phase 2b names the TS/TSX grammars and mixed-manifest workspaces; RFC-003 LF-7 | **KEEP, consumer due** |

`Files` counts tracked entries, symlinks included; `Lines` counts text lines only.

## 3. KEEP, consumer due — the document that makes it keep

| Fixture | Document and anchor | What the consumer must assert |
| --- | --- | --- |
| `malformed-source` | `docs/rfc/RFC-003-parsing-and-language-frontends.md:154` (FR-LF-006), `:172` (NFR-LF-005), `:663` (LF-3); `docs/bible/ROADMAP.md:116` | Indexing the package yields facts from `valid.rs`, a `Partial` parse record with byte ranges for `malformed.rs`, exit success, and every other file identical to a run without it |
| `rust-workspace` | `docs/bible/ROADMAP.md:114`; `docs/rfc/RFC-003-parsing-and-language-frontends.md:663` | Per-crate ownership, the three packages, `api -> core` and `cli -> core` path dependencies, and `use core::Config` resolving to the sibling crate rather than staying an unresolved reference |
| `typescript-monorepo` | `docs/bible/ROADMAP.md:119` (Phase 2b work) and `:128` (its acceptance bullet); `docs/rfc/RFC-003-parsing-and-language-frontends.md:667` (LF-7) | Three workspace packages, `ui -> core` and `api -> core` from both `package.json` and `tsconfig.json` references, and one snapshot that is stable twice |
| `mixed-language-project` | `docs/bible/ROADMAP.md:128` ("Mixed-language and mixed-manifest workspaces work"); `docs/rfc/RFC-003-parsing-and-language-frontends.md:162` (FR-LF-014), `:667` | Two projects from one root, one Cargo package and one npm package in a subdirectory, Rust and TSX files owned by their own project, and no cross-language edge that the syntax cannot prove |
| `javascript-project` | `docs/bible/ROADMAP.md:119` (JavaScript and JSX grammars) | CommonJS `require` of `lodash` and `axios` become imports with a package entity, `module.exports` exposes three symbols, ranges are present |

One caveat that belongs with the KEEPs, not hidden in a risk list:
`docs/bible/TESTING_PERFORMANCE_SECURITY.md:31` (the fixture catalogue) is the document that actually specifies
integration fixtures over checked-in workspaces, and its catalogue lists **24 categories**
with mostly different names — `rust-workspace-multiple-crates`,
`rust-nested-manifests`, `ts-project-references`, `pnpm-monorepo`,
`mixed-language-workspace`, `js-jsx-project`, `symlink-policy`. Only three of the 24 match a
directory by exact name (`no-manifest-project`, `malformed-source`, `ignored-files`), and of
those three one is KEEP, one is NEEDS A TEST NOW and one is DELETE. So these five keep
because a named acceptance criterion elsewhere needs the *shape*; whether the kept directory
is also renamed into that catalogue is a documentation decision, not a fixtures decision.

## 4. NEEDS A TEST NOW — real behaviour, no slice scheduled

`docs/bible/phases/PHASE-01-DISCOVERY.md` records both gaps as unmet acceptance criteria
(`[ ]`), which is exactly the "the fix is a test" case.

| Fixture | Open criterion | What a test would assert, and what happens today |
| --- | --- | --- |
| `ignored-files` | `PHASE-01-DISCOVERY.md:42` — "Ignore precedence is explicit and fixture-tested … the `tests/fixtures/ignored-files` fixture is not read by any Rust test" | A file matched by `.gitignore`, by `.ignore` and by `.archide.ignore` is excluded with `ExcludedByIgnoreRule`, and a negated pattern in a later file wins. Today `.gitignore` and custom patterns are tested (`walker_tests.rs:179`), but **no test ever writes a `.ignore` file** and `ignore.rs` carries no `#[cfg(test)]` at all, so the middle layer of the documented precedence chain is untested |
| `nested-projects` | `PHASE-01-DISCOVERY.md:36` — "Nested manifests are associated with the correct project/package scope" | `outer/inner` and `outer/another` are attributed to their own directories. Today this assertion would **fail**: all four adapters hardcode `root_path` to `"."` (`crates/architecture-infrastructure/src/manifest.rs:62`, `:105`, `:204`, `:228`, `:333`, `:408`), which is why the existing test only counts projects |
| `multiple-manifests` | Same criterion as above | Three projects, three packages, `service-a -> shared` and `service-b -> shared` as declared path dependencies, each attributed to its own directory — also failing today for the same reason |

The two nested-manifest fixtures are the only checked-in trees with that shape, and
`ignored-files` is the only tree with ignore files at all — so deleting them would delete
the evidence an open criterion waits for. But it cannot be used as-is:
`ignored-files` does not contain a single entry its README advertises (see §6), so the
first step of that test is to complete the fixture, and that step is inside
`tests/fixtures/**`.

## 5. DELETE — what would be lost, and why nothing needs it

| Fixture | What would be lost | Why nothing needs it |
| --- | --- | --- |
| `basic-project` | A one-package demonstration tree and a README whose "expected graph" is prose | The shape is the default of three inline helpers (`setup_test_workspace`, `setup_cargo_package`, `setup_test_rust_workspace`) and its behaviour is pinned twice (`manifest_adapters_tests.rs:215` `test_cargo_single_package_detection`, `workspace_discovery_tests.rs:140` `test_discover_projects_cargo_single`). No acceptance criterion and no document names it |
| `no-manifest-project` | Two source files with no manifest | Inferred-project discovery is pinned inline (`workspace_discovery_tests.rs:189` `test_discover_projects_inferred`, helper at `:36`), and ROADMAP Phase 2a's fixture criterion is about extraction output of a language, not about a manifest-less tree |
| `symlinks` | Two link entries: a directory link and a file link, plus the referent of `PARSER-EVIDENCE.md:66` in the §3 corpus arithmetic | Both policies are already tested against links created at test time (`walker_tests.rs:241` `test_symlink_not_followed_by_default`, `walker_tests.rs:423` `test_symlink_entry_reported_as_not_followed`), which is portable and costs two `std::os::unix::fs::symlink` calls. The committed file link is also broken — `src/symlink_to_lib.rs` points at `src/lib.rs` from inside `src/`, so it resolves to `src/src/lib.rs`, which does not exist — so as committed it never demonstrated the "file symlink to a real file" case its README claims |

Deleting `symlinks` has one documentation cost, and it is not in a fixture: the §3 corpus
arithmetic in `docs/rfc/rfc-003/PARSER-EVIDENCE.md:66` and `:68` explains the gap between 109 and
111 files by naming `tests/fixtures/symlinks/linked_src` as a followed directory symlink.
Those numbers stay true of the dated tree `dbd3d93` they were measured on, but the path
stops existing in the current tree. Same for `tests/fixtures/malformed-source/src/malformed.rs`
if it were ever deleted. Because those citations carry no line numbers, the documentation
gate does not refuse them — `scripts/check-docs.py` classifies a path that does not exist as
a dead citation only when it is written `path:NN`, and honours a
`<!-- check-docs: intentional-dead-citation -->` marker for exactly that case. Whoever runs
the deletion decides between the marker and a banner, and both are outside
`tests/fixtures/**`.

## 6. Defects found while reading (not fixed here)

1. **`ignored-files` is hollow.** Its README describes `target/ignored.rs`,
   `local-config.toml`, `test-output/`, and promises `.ignore` and `.archide.ignore`
   coverage. The tracked tree contains none of them: `Cargo.toml`, `.gitignore`, `src/lib.rs`
   and the README. It therefore cannot distinguish an ignore rule that works from a walker
   that found nothing to exclude.
2. **`PARSER-EVIDENCE.md:68` cites a file that was never in git.** The line says the prune
   rule removes `tests/fixtures/ignored-files/target/ignored.rs`; `git log --all --oneline --
   'tests/fixtures/*/target/*'` is empty and the path is absent on every branch, because the
   fixture's own `.gitignore` contains `/target`. It was an untracked local file in the
   measurement session. The measurement's 111 still reproduces on a clean checkout (109 from
   `find`, plus the two files reachable through `linked_src`), so the number survives and the
   sentence does not.
3. **`symlinks/src/symlink_to_lib.rs` is a dangling link** (§5).
4. **`mixed-language-project/client/tsconfig.node.json` includes `vite.config.ts`**, which
   does not exist in the fixture.
5. **No fixture README is assertable.** All eleven state "Expected graph nodes" and "Expected
   graph edges" as prose. ROADMAP Phase 2a's criterion is *exact* expected extraction and
   resolution output, so a consumer test cannot compare against a README; the golden has to
   be written (PR #78's `.expected.txt` files under
   `crates/architecture-infrastructure/tests/fixtures/rust/` are the only such shape in the
   tree, and they belong to a different directory).

## 7. What the deletion run would remove, and what it must not do first

Deletion set — the three DELETE verdicts and nothing else:

| Item | Count |
| --- | --- |
| Directories | 3 (`basic-project`, `no-manifest-project`, `symlinks`) |
| Tracked entries | 11 (9 regular files, 2 symlinks) |
| Text lines | 111 (37 + 38 + 36) |

The other eight stay: five because a document names the shape, three because an open
acceptance criterion names the fixture and the test is the missing piece.

Order, if the owner approves that set:

1. Fix the documentation the deletion touches. `docs/rfc/rfc-003/PARSER-EVIDENCE.md:66` and `:68`,
   `docs/bible/PHASE-01-IMPLEMENTATION-REPORT.md:203` and
   `docs/bible/PHASE-00-IMPLEMENTATION-REPORT.md:204` all describe the eleven as present.
   None of those files is in this task's edit surfaces, so this step needs its own
   authorisation.
2. Then delete, in one commit, with this table's §5 in the message.
3. Then the three `NEEDS A TEST NOW` tests, and the fixture repair that `ignored-files`
   needs before any of them can be honest.

Nothing in this run decides between "Phase 2a's per-language fixture is `rust-workspace`"
and "it is the per-construct golden set PR #78 already built under
`crates/architecture-infrastructure/tests/fixtures/rust/`". PR #78 (open, not merged) reads
none of the eleven. If the owner settles that in favour of #78's shape, `rust-workspace`
moves from KEEP to DELETE and the deletion total becomes 4 directories, 19 tracked entries
and 214 text lines.
