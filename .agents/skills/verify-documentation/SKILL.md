---
name: verify-documentation
description: The gate a documentation-touching pull request must pass here — run python3 scripts/check-docs.py and paste the exact command, its exit code and its full output, then answer the five hand-checks the gate cannot see. Use when a change touches any .md, .proto or contract comment, or when reviewing such a pull request.
---

# verify-documentation

`AGENTS.md` §2 routes here when a change touches any `.md`, `.proto` or contract comment. The
observable exit condition is the last section of this file; nothing above it counts as done on its
own.

The rules are not this skill's. They belong to:

- `docs/WAY-OF-WORKING.md` §8 — the obligation, and the three things the PR shows.
- `scripts/check-docs.py` — what the gate checks, what it deliberately does not, and the flags.
- `.github/workflows/ci.yml`, job `docs` — the enforcement. CI is the gate; the hand run is the
  backstop (`scripts/check-docs.py` module docstring; `docs/WAY-OF-WORKING.md` §8).
- `CONTRIBUTING.md` §2 — an accepted decision is not retro-edited, and who may amend it.
- `.github/pull_request_template.md` — where the output goes, under "Cómo se verifica".

## Trigger

- Adding or modifying any `.md`, any `.proto`, or a comment inside a contract file.
- Reviewing a pull request that did: the pasted output is the first thing to read, before the diff.
- Also when a change renames a file, moves a section, or adds a crate — the citations of every other
  document can rot in the same commit.

## The command, and what the pull request shows

From the repository root, on the branch as it will enter:

```bash
python3 scripts/check-docs.py
```

Record three things in the PR body under "Cómo se verifica" (`docs/WAY-OF-WORKING.md` §8): the exact
command, its exit code, and the entire output — not a summary of it. A PR that says "corrí el gate"
tells the reviewer nothing: a clean run and a run that never happened look identical. Findings are
pasted too, each with its disposition, which is one of: fix the citation, fix the document that makes
it, write the hash the finding prints for a citation that carries none, or end the citing line with
`<!-- check-docs: intentional-dead-citation -->` and say why that path is deliberately not in this
tree. The marker is printed on every run, so it stays visible instead of silent.

Exit codes are the contract (`docs/WAY-OF-WORKING.md` §8; `scripts/check-docs.py`):

- `0` — no enforced violation.
- `1` — at least one enforced violation.
- `2` — the gate could not evaluate the tree because a document changed shape. Fix the parser; do not
  relax the check, and do not report `2` as a pass.

The other flags, and what each one does to that exit code:

- `--quiet` — print no summary; findings and marked citations are still printed, and the exit code
  is unchanged.
- `--root DIR` — evaluate another tree instead of this repository; it is the way the tests reach the
  gate, not a way to make this tree pass.
- `--report-c3` — print the C3 findings and leave the exit code alone, while C1 and C2 stay enforced;
  the explicit opt-out for a tree in the middle of a migration, not what a PR runs.
- `--emit-citation-hashes` — print, one per line on stdout, every citation that can be pinned and
  carries no hash, with the hash of the content it finds now appended: the patch the backfill
  applies. It relaxes nothing. Findings go to stderr and the exit code still reports them, so a tree
  with unpinned citations exits `1` while printing the patch that fixes it.

`--enforce-c3` was removed on purpose. Do not invent a flag to get a green run.

## What the gate checks

**C1 — status parity.** `docs/bible/DECISIONS.md` rows and `docs/bible/decisions/*.md` must agree on
status, but only inside the one-to-one id range: the register itself declares the boundary in its
"Register convention:" sentence, and below it (`ADR-001`..`ADR-007` cover several rows each) the
numbering differs, so those rows and files are skipped and counted rather than mapped by guesswork.
The parenthesised date is not part of the status, and prose after an em dash is prose, not status.

**C2 — register integrity.** No duplicated identifier in the register's id column, and inside the
one-to-one range every ADR file has a row and every row has a file.

**C3 — `path:line@sha256:<16 hex>` citations in current documents are checked against the tree.**
The cited file must exist, the cited line must exist, and the line must say what the citation
declares: the citation carries the sha256 of the content it expects, the gate hashes the live lines
and compares. The hash lives inside the citation and not in a sidecar, so the reader of the sentence
sees what the citation expects. It is the sha256 of those bytes, stdlib `hashlib`, truncated to 16 hex
characters — the same algorithm as `scripts/claims.toml`, which keeps the whole digest — and it
covers the cited lines — each with trailing whitespace stripped and nothing else, so a reformat
counts as a change — joined in citation order; `path:12-14,36` is one block, and a single-line
citation is the one-line case of the same rule. A line that is gone and a line that changed are
separate findings (issue #82, S2), and the second prints the hash expected, the hash found and the
lines as they read now, because whether the sentence or the citation is wrong is a reader's decision
and not the gate's. A citation the gate cannot pin is a class of its own rather than a silent pass:
above eight lines it is a region and not a content anchor, it is counted with the files it lives in,
and a hash written on it is a finding because the gate would not compare it.

Its scope is narrower than it looks:

- a document is historical when a blockquote banner in its first 40 lines has a bold lead-in starting
  with "Historical" or "Partially historical"; those cite dead paths on purpose, are skipped, and are
  counted in the output;
- only repository-root-relative citations are checkable; one whose first path segment is not a
  top-level entry of the tree is counted as ambiguous and not checked;
- citations inside fenced code blocks are transcripts of past measurements, not pointers;
- a marked citation is refused when the cited file still exists — a wrong line in a live file is a
  rotted pointer to fix, not a quotation to keep;
- a citation that resolves, names at most eight lines and carries no hash is a finding (issue #82,
  S7). The finding prints the exact token to write, which is the token `--emit-citation-hashes`
  prints, and `scripts/backfill-citation-hashes.py` is what writes them. The classes above are not
  that finding: a region, a fenced transcript, an ambiguous path, a dead citation and a historical
  document keep the count they already had, reported under their own heading, so the number the
  summary gives for citations carrying no hash is the number of this finding.

## What the gate does not catch

**Prose claims about numbers and membership — the class that has failed most often in this
repository.** A sentence that says a crate depends on another crate, that a layer links five crates,
that a workspace holds six or seven, that there are five ports or N RPCs, is not a `path:line`, so C3
never looks at it, and C1 compares status strings only. The gate exits `0` while the sentence is
false. Both of these are live instances, read on 2026-12-10:

- `README.md:278` states that `application` depends on `domain` and `models`; the manifest,
  `crates/architecture-application/Cargo.toml:7`, declares `architecture-domain` only and records the
  removal of that temporary edge. The gate is silent on the pair.
- `docs/HOW-IT-WORKS.md:5` says there are seven crates; `README.md:267` says six under `crates/` plus
  the host. Two counts of the same set, and neither sentence names the set it counts.

The rest of the gap is declared in `scripts/check-docs.py` under "What it does not check", and
`docs/WAY-OF-WORKING.md` §8 repeats it: whether a document declares itself a proposal while another
cites it as binding; assertions about repository state (a file "not on main", a branch, a merge);
dates taken from an author date instead of the merge; volatile PR references; issue bodies that
describe an older tree. What C3 does catch, since issue #82 and S7, is the hole it was extended for
(issue #82, L2): a line that exists and no longer says what the citation was written for, because the
hash the citation declares no longer matches it. What no hash can decide is whether it was ever about
the line the sentence is speaking of — a citation pinned to the wrong line, or re-pinned mechanically
instead of read, matches and passes — so the sentence around a green citation is still the author's
to read. Extending the gate needs owner approval (issue #44, `scripts/check-docs.py`).

## The questions the author answers by hand

Ask each one as a question about this diff. An answer of "looks fine" is not an answer.

1. **Does the document claim something the tree contradicts?** Take the sentence, find the artifact
   that decides it — a `Cargo.toml`, a `.proto`, a register row, a file listing — and read that
   artifact. For a dependency claim the manifest decides, not the `use` statements: the compilation
   edge counts even if nothing exercises it, and a transitive edge authorises no naming
   (`docs/LAYERS.md` §3).
2. **Did a decision change without its sentences following?** `CONTRIBUTING.md` §2: an accepted
   decision is not retro-edited; the amendment or the substitution is its owner's act, and until then
   the decision says what it said. So: does this PR change a decision, and if so, do the document's
   header status, its register row in `docs/bible/DECISIONS.md`, and every sentence that repeats it
   now agree? C1 compares the status string only, never the sentences.
3. **Is a superseded statement preserved and closed rather than deleted?** The pattern this repository
   uses is `docs/bible/decisions/ADR-031-layered-architecture-and-core-isolation.md:15`: the original
   sentences stay, and the correction is added with its date and its evidence. History removed leaves
   the next reader unable to tell "never true" from "no longer true"; history closed answers both
   questions. Ask what this PR removes, and whether it removed the statement or only its truth.
4. **Is a citation to a file that exists but a line that does not?** C3 checks the unmarked,
   unfenced, root-relative citations of current documents that name at most eight lines — so name
   which of your citations fall outside that set: a marked one, one inside a fenced block, one in a
   document with a historical banner, one whose first segment is not a top-level entry, one that names
   more lines than the gate pins. Those are unchecked by construction. Open each and read the line:
   does it exist, and does it say what the citing sentence says it says? A hash does not answer the
   second question for you; it only proves the line still reads the way the citation was pinned.
5. **Is a count stated in one place and a different count in another?** `grep` the number in words and
   in digits across `README.md`, `AGENTS.md`, `docs/` and `odd/tasks/`, then write down the set each
   count is over. A bare number is ambiguous the moment two sets exist — crates under `crates/`
   versus crates including the host, ports versus adapters, rows versus files.

## Exit condition

The change passes this skill when every item below is true, and the evidence is in the PR body:

- `python3 scripts/check-docs.py` was run from the repository root; the exact command, its exit code
  and its whole output are pasted under "Cómo se verifica".
- Exit code is `0`. `1` means the branch is not ready; `2` means the parser must be fixed.
- Every finding in that output, if there was one, is resolved and its disposition is stated — fixed,
  attributed, or marked with `<!-- check-docs: intentional-dead-citation -->` and a reason. No
  `--report-c3` was used to reach `0`.
- Each of the five questions above is answered in writing, with the artifact or the command that
  answered it. A question whose answer is "the document contradicts the tree" is answered by fixing
  the sentence in this PR and re-running the gate.
- A green CI run is not the evidence (`docs/WAY-OF-WORKING.md` §8): CI is the enforcement, and the
  pasted run says what the branch said when the PR was opened.
