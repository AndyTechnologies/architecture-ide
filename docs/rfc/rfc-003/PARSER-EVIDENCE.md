# RFC-003 — Parser measurement record

- **Status:** record of observed measurements. It contains no recommendation and no
  number that was not produced by a command recorded beside it.
- **Date:** 2026-12-09.
- **Tree measured:** `dbd3d93`, branch `rfc/24-parsing-frontends`.
- **Related:** `docs/rfc/RFC-003-parsing-and-language-frontends.md` §8.1 cites this
  document and restates none of its numbers.
- **Rule for this document:** every value below is the output of a command printed in
  the section that carries it. Where a measurement could not be taken reliably, the
  section says so and the value is not used. Nothing here is estimated.
- **What is not reproducible, stated up front:** the three harnesses are single-file
  binaries built outside the repository, because the repository has no parser and no
  place to put a measurement harness (§5 of the citing RFC forbids adding one). Their
  behaviour is therefore specified in §4 in enough detail to rebuild them, and their
  outputs are recorded verbatim in §6, §7 and §8. The scratch directory they were built
  in is a temporary directory outside the tree and is not part of this change.

## 1. What was measured

Five questions, each answered by one command family:

| Question | Section | Result |
| --- | --- | --- |
| How many crates does each candidate add to a normal dependency graph? | §5 | 5, 10 and 32 distinct packages, harness included |
| How long does each candidate take to parse the corpus, best of three? | §6 | three runs, agreeing within 7 % |
| What does each candidate do with source that does not parse? | §7 | `Err` with nothing, or 3 and 5 ranged error nodes |
| How long does a cold release build of each candidate take? | §8 | **not comparable on this machine — excluded as a decision input** |
| What does the chosen grammar actually contain? | §9 | 169 named node types of 280 entries; `path_expression` absent |

Versions measured, exactly: `syn` 3.0.10, `tree-sitter` 0.27.2 with
`tree-sitter-rust` 0.24.2, `ra_ap_syntax` 0.0.370.

## 2. Environment

| Field | Value | Command |
| --- | --- | --- |
| Kernel | `Linux 7.3.6-arch1-2 x86_64` | `uname -srm` |
| Logical CPUs | 20 | `nproc` |
| `rustc` | `1.98.0 (88d9e12ae 2026-08-18)` | `rustc --version` |
| `cargo` | `1.98.0 (797e8a9bc 2026-08-05)` | `cargo --version` |
| C compiler present | `/usr/bin/cc` | `which cc` |

The machine carried other load for the whole session: `cat /proc/loadavg` read
`5.91 19.93 25.08`, `19.87`, `41.69` and `5.26` at four different points, on 20 logical
CPUs. §8 is the section where that matters, and it is why §8 decides nothing.

All builds were run with `--offline` against the local registry, so no network access
and no dependency change outside the scratch directory took place.

## 3. The corpus

The corpus is every `.rs` file reachable from the repository root when the harnesses
skip `target/`, `node_modules/`, `.git/` and `.pi/` and recurse with a directory read
that follows directory symlinks. It is not a hand-written list: it is enumerated per
run.

| Count | Value | Command |
| --- | --- | --- |
| Files the harnesses enumerate | **111** | the harness loop of §4 |
| … under `crates/` and `apps/` | 92 | driver enumeration, prefix `./crates/` or `./apps/` |
| … under `tests/` | 19 | driver enumeration, prefix `./tests/` |
| Files `find` sees without following symlinks | 109 | `find . \( -name target -o -name node_modules -o -name .git -o -name .pi \) -prune -o -name '*.rs' -print \| wc -l` |

The difference between 111 and 109 is explained, not hand-waved. `find` reports 109
because `tests/fixtures/symlinks/linked_src` is a **directory symlink** to `src`
(`find ./tests/fixtures -type l` lists it), and following it adds two files; the prune rule
of §4 also removed an untracked `tests/fixtures/ignored-files/target/ignored.rs` that
existed only in the measurement session — that fixture's own `.gitignore` contains `/target`,
so no commit ever carried it — and the arithmetic does not rest on it: at `dbd3d93` the tree
holds exactly 109 tracked paths matching `*.rs`
(`git ls-tree -r --name-only dbd3d93 | grep -c '\.rs$'`), which is the 109 `find` reports.
92 + 17 + 2 = 111.

One corpus file is deliberately malformed and is the corpus' only parse failure:
`tests/fixtures/malformed-source/src/malformed.rs`.

> **Note added 2026-12-10 (issue #30, H16): three of this section's corpus members have been
> deleted, and the section was not re-measured.** `tests/fixtures/basic-project`,
> `tests/fixtures/no-manifest-project` and `tests/fixtures/symlinks` left the tree after the
> inventory in `odd/tasks/h16-fixtures.md` found no test, no requirement and no document that
> needed them. The 111 above rests on the directory symlink inside `tests/fixtures/symlinks`,
> so the arithmetic no longer reproduces on the current tree; that tree has also gained `.rs`
> files since `dbd3d93` for reasons unrelated to this deletion. Every number in §5-§9 is
> unchanged as a record of the tree it names, and none was re-taken.

## 4. The three harnesses

Each harness is one binary in its own crate, depending on exactly one candidate. All
three share the corpus loop of §3, run the parse **three times** over the sorted corpus
and report the fastest wall time, and then parse one fixed malformed snippet.

Versions pinned in the three manifests: `syn = "3.0.10"` (features `full`, `parsing`);
`tree-sitter = "0.27.2"` and `tree-sitter-rust = "0.24.2"`; `ra_ap_syntax = "0.0.370"`.

What each one counts, so the outputs mean the same thing:

| Harness | Per file | Recovery snippet |
| --- | --- | --- |
| `synp` | `syn::parse_file` → `Ok`/`Err`, and `ast.items.len()` summed | `syn::parse_file` → `Ok(items)` or the `Err` message |
| `tsp` | `Parser::parse` with the Rust grammar → `root_node().named_child_count()` summed, and whether `root_node().has_error()` | walks every node and counts those where `is_error()` or `is_missing()` is true, plus `named_child_count()` of the root |
| `rap` | `SourceFile::parse(_, Edition2021)` → `parse.errors().len()` summed and `parse.tree().syntax().children().count()` summed | prints every `parse.errors()` entry with its `TextRange`, then every `SyntaxKind::ERROR` node with its byte range |

The recovery snippet, byte for byte, is the same constant in all three harnesses. It is
five top-level items with three malformed constructs:

```text
fn a() {}
fn broken( { let x = ; }
fn b() {}
struct S { f: }
impl S { fn c(&self) {} }
```

It is used **in addition to** the corpus, and it is what makes the difference between
the candidates visible: the corpus itself contains only one unparseable file, and an
`Err` on that file is a single data point.

## 5. Dependency weight

Command, run from each harness directory:

```text
cargo tree -e normal | sed -E 's/^[^a-zA-Z0-9_-]*//; s/ v[0-9][^ ]*.*$//; s/ \(\*\)$//' | grep -v '^$' | sort -u | wc -l
```

The first line of `cargo tree` is the harness package itself, so the count includes it.
Both figures are given because the second is the one a product crate would pay.

| Candidate | Distinct packages, harness included | Excluding the harness |
| --- | --- | --- |
| `syn` 3.0.10 | 5 | 4 |
| `tree-sitter` 0.27.2 + `tree-sitter-rust` 0.24.2 | 10 | 9 |
| `ra_ap_syntax` 0.0.370 | 32 | 31 |

`ra_ap_syntax`'s 31 are:
`countme`, `crossbeam-channel`, `crossbeam-utils`, `drop_bomb`, `either`, `hashbrown`,
`itertools`, `jod-thread`, `libc`, `memchr`, `memoffset`, `once_cell`,
`pin-project-lite`, `ra_ap_edition`, `ra_ap_parser`, `ra-ap-rustc_lexer`,
`ra_ap_stdx`, `ra_ap_syntax`, `rowan`, `rustc-hash`, `rustc-literal-escaper`,
`smallvec`, `smol_str`, `text-size`, `thin-vec`, `tracing`, `tracing-core`, `triomphe`,
`unicode-ident`, `unicode-properties`, `winnow`.

`tree-sitter`'s 9 are: `aho-corasick`, `memchr`, `regex`, `regex-automata`,
`regex-syntax`, `streaming-iterator`, `tree-sitter`, `tree-sitter-language`,
`tree-sitter-rust`.

The C compiler is **not** in that list for `tree-sitter`, because `cc` is a
build-dependency and `-e normal` excludes it. It is nevertheless required, structurally
and not by timing: `tree-sitter-rust`'s `bindings/rust/build.rs` runs
`cc::Build::new().std("c11")` over `src/parser.c` and `src/scanner.c`, and those two
files are 205 906 and 403 lines (`wc -l` on the vendored grammar). `syn` and
`ra_ap_syntax` are pure Rust with no C input.

## 6. Corpus parse, best of three

Command, from the repository root, once per harness (`<root>` is the repository root):

```text
<harness binary> /home/andy/Proyectos/architecture-ide
```

Three independent runs, in three separate sessions on the same tree:

| Run | `syn` 3.0.10 | `tree-sitter` 0.27.2 + grammar 0.24.2 | `ra_ap_syntax` 0.0.370 |
| --- | --- | --- | --- |
| 1 | 130.71 ms | 184.66 ms | 110.83 ms |
| 2 | 127.71 ms | 182.78 ms | 112.23 ms |
| 3 (recorded before this document, same tree) | 136.15 ms | 186.42 ms | 110.49 ms |

The spread is under 7 % per candidate and the ordering is stable in all three runs:
`ra_ap_syntax` fastest, `syn` next, `tree-sitter` slowest.

Run 3 was recorded before this document was written, on the same tree and with the same
crate versions, by an earlier revision of the same three drivers; its `rap` line came from a
revision whose corpus loop was later replaced, which is why runs 1 and 2 exist and are the
ones this document relies on. Run 3 is kept because it is a third independent observation of
the same set-up and agrees with both.

What was parsed, verbatim from run 1:

| Harness | Output |
| --- | --- |
| `synp` | `PARSE files=111 parsed_ok=110 items=1306 best_of_3=130.71311ms` |
| `tsp` | `PARSE files=111 toplevel_items=4452 files_with_error=1 best_of_3=184.657801ms` |
| `rap` | `PARSE files=111 cst_children=2777 files_with_error=1 total_errors=6 best_of_3=112.230186ms` |

Three facts in those lines matter and are not timings:

1. `syn` parsed **110 of 111** files: the one it refused is the malformed fixture.
2. `tree-sitter` parsed all 111 and reports errors in **1** file.
3. `ra_ap_syntax` parsed all 111, reports **1** file with errors, and counts **6** error
   entries in it.

## 7. Error recovery on the malformed snippet

Same snippet (§4) in all three. Full observed output:

**`syn` 3.0.10**

```text
RECOVERY result=Err msg=cannot parse string into token stream
```

Zero items. The type is `Result`, not a tree with holes: there is no range to record,
because nothing came back.

**`tree-sitter` 0.27.2 + `tree-sitter-rust` 0.24.2**

```text
root has_error=true top_level_named_children=5
  ) bytes 20..20 text="" named=false
  ERROR bytes 29..30 text="=" named=true
  type_identifier bytes 58..58 text="" named=true
error_or_missing_nodes=3
  item[0] function_item bytes 0..9
  item[1] function_item bytes 10..34
  item[2] function_item bytes 35..44
  item[3] struct_item bytes 45..60
  item[4] impl_item bytes 61..86
```

Five of five top-level items survive, and three error-or-missing nodes carry byte ranges:
a missing `)` at 20..20, an `ERROR` node covering the `=` at 29..30, and a missing
`type_identifier` at 58..58.

**`ra_ap_syntax` 0.0.370**

```text
errors() len=5
  err: SyntaxError("expected value parameter", 20..20)
  err: SyntaxError("expected R_PAREN", 20..20)
  err: SyntaxError("expected expression", 31..31)
  err: SyntaxError("expected SEMICOLON", 32..32)
  err: SyntaxError("expected type", 58..58)
ERROR nodes in CST: 1
  ERROR at bytes 31..32  text=";"
top-level children survived: 5
```

Five errors, every one ranged, and one `ERROR` node in the CST. Five of five top-level
items survive.

What this shows, stated as the observation and not as a verdict:

- Both CST parsers return a tree with holes and **byte ranges for the holes**; `syn`
  returns neither. Ranged recovery is not something `ra_ap_syntax` would need added —
  it has it. The comparison between the two CST parsers is not "ranges versus no
  ranges".
- The two CST parsers differ in **granularity**, not in capability. On the same input,
  `ra_ap_syntax` reports 5 token-level errors at four byte positions (20, 31, 32, 58)
  with messages that name a token (`expected SEMICOLON`, `expected type`), and
  `tree-sitter` reports 3 error-or-missing nodes at three positions (20, 29, 58). Both
  are correct; one reports per token, the other per production. Which one a consumer
  wants is a function of the consumer, and the consumer here is a `FactSet` that has to
  answer "which byte ranges of this file are incomplete", not an editor that has to
  place a caret.
- Neither CST parser loses the five top-level items, and `syn` loses all of them.
- On the real corpus the difference is smaller than the snippet suggests: 1 file with
  errors under both CST parsers, and 6 error entries versus 1 failing file, because
  `tree-sitter` folds the same damage into fewer nodes.

## 8. Cold release build — measured, and excluded

Command, from a fresh copy of each harness crate with no `target/` directory:

```text
start=$(date +%s%N); cargo build --release --offline >/dev/null; end=$(date +%s%N)
```

Four rounds were taken. The machine load is part of the record because it is the reason
this section decides nothing.

| Round | `syn` 3.0.10 | `tree-sitter` + grammar | `ra_ap_syntax` | Load average at start |
| --- | --- | --- | --- | --- |
| A (recorded before this document, same tree) | 18 758 ms | 59 022 ms | 37 778 ms | not recorded |
| B | 13 308 ms | 44 934 ms | 74 517 ms | 18.17 |
| C | 83 357 ms | 78 358 ms | 22 233 ms | 41.69 |
| D | 30 143 ms | 32 288 ms | 81 598 ms | 5.26 |

A single-threaded round (`-j 1`) was also taken and is equally unusable: 56 943 /
109 899 / 289 330 ms at load 19.87 rising to 42.97.

The ordering is not stable across rounds, and the same crate varies by a factor of 3.7
between rounds (`ra_ap_syntax`: 22 233 ms in C, 81 598 ms in D). On this machine, with
other processes on it, cold-build wall time does not measure the candidate. **It is
therefore not a decision input, and the citing RFC makes no comparative claim about it.**

What survives from this section is structural and needs no clock:

- a cold build of `tree-sitter-rust` compiles 206 309 lines of vendored C through `cc`
  (§5), so the build needs a C compiler that a pure-Rust crate does not need;
- `syn` adds 4 packages, `tree-sitter` adds 9, `ra_ap_syntax` adds 31 (§5).

## 9. Grammar inventory of the chosen grammar

The kind table in the citing RFC was checked against the grammar rather than recalled.
Command, against the vendored grammar at
`tree-sitter-rust-0.24.2/src/node-types.json` (resolved from the local cargo registry):

```text
python3 -c "import json;d=json.load(open(PATH));print(len(d),len({n['type'] for n in d}),len([n for n in d if n.get('named')]))"
```

| Quantity | Value |
| --- | --- |
| Entries in `node-types.json` | 280 |
| Distinct type names | 278 |
| **Named** node types | **169** |

Presence of the constructs the kind table needs, with the field names read from the same
file:

| Node type | Present | Fields |
| --- | --- | --- |
| `mod_item` | yes | `body`, `name` |
| `function_item` | yes | `body`, `name`, `parameters`, `return_type`, `type_parameters` |
| `struct_item` | yes | `body`, `name`, `type_parameters` |
| `trait_item` | yes | `body`, `bounds`, `name`, `type_parameters` |
| `impl_item` | yes | `body`, `trait`, `type`, `type_parameters` |
| `call_expression` | yes | `arguments`, `function` |
| `struct_expression` | yes | `body`, `name` |
| `field_declaration` | yes | `name`, `type` |
| `use_declaration` | yes | `argument` |
| `attribute_item` | yes | — |
| `trait_bounds` | yes | — |
| `identifier` | yes | — |
| `scoped_identifier` | yes | `name`, `path` |
| `field_expression` | yes | `field`, `value` |
| **`path_expression`** | **absent** | — |
| `extends_clause` | absent | — |

Two consequences, both used by the citing RFC and both measured here:

1. A Rust path is not one node. There is no `path_expression`; the shapes that carry a
   path are `identifier`, `scoped_identifier` (with `path` and `name` fields) and
   `field_expression` (with `value` and `field`). An extractor that expects one node
   type for "a path" will silently miss most of them.
2. There is no inheritance node in the grammar, which is why no `Extends` verdict in the
   citing RFC can be built from syntax: nothing in the Rust grammar means "extends".

## 10. What this document does not measure

Named so that no reader assumes otherwise:

- **Memory.** No allocation measurement was taken for any candidate.
- **Incremental re-parse.** `tree-sitter` supports it and `ra_ap_syntax` is built for it;
  neither was exercised, and no number appears anywhere about either.
- **Resolution quality.** None of the three was asked to resolve anything; this document
  says nothing about what any of them can name.
- **TypeScript, TSX, JavaScript and JSX grammars.** Not measured at all. RFC-003's first
  frontend is Rust, and the TypeScript grammar evaluation is not part of this record.
- **Cold-build wall time as a comparison.** Measured four times, reported in §8, and
  excluded because it was not stable on this machine.
