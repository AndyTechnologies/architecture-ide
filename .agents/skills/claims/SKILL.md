---
name: claims
description: "How to write a claim so it can be checked, and what to do when a decision changes: the forms a claim takes, grepping for every statement of the old decision, and the three groups the hits fall into. Use when changing a decision, a number or a membership that another document already asserts."
---

# Claims

**Rule:** a claim is written so that a command can decide it, and changing a decision means finding
every statement of the old one — not the one statement you were assigned.

## Why this skill exists

Because the failure is not hypothetical here. A decision changed and the
sentences describing it did not follow, repeatedly and in writing. PR #55: the claim lived in four
places, and "fixing some of them would have been worse than fixing none". PR #68: an amendment left
two places still planning thirteen relation kinds when the document said six. PR #70: a section
agreed with its own outcome in three sentences and disagreed in ten more references. Each was
correct work followed by a stale copy of the same sentence a few lines away.

## 1. The forms a claim takes

| Form | Example in this repository | What decides it |
| --- | --- | --- |
| **path:line@sha256** | `crates/architecture-application/src/ports.rs:221@sha256:0beb7dcd38a86450`; `docs/bible/DECISIONS.md:37@sha256:5f26083af7f4ebf4` | The file exists, the line exists, and the line still reads what the citation declares: the sha256 of the cited content, carried inside the citation, is what `python3 scripts/check-docs.py` check C3 compares against the tree. A citation the gate can pin and that carries no hash is a finding, and `scripts/backfill-citation-hashes.py` is what writes them. Both examples pass the gate as this is written; a hash is true of the line as it reads, so copying one is a claim you re-check.
| **a count** | "119 tests", "35 rows, 12 ADR files", "the 13 relation kinds", "six library crates" | Re-run the count with the command that produced it. Counts rot silently and then get quoted onward. |
| **a membership** | this crate lives in that layer; this document is in the RFC series; this port is in `application` | The owning table, read at the named commit: `docs/LAYERS.md` §2, `docs/rfc/RFC-SERIES-MAP.md` §3, `crates/architecture-application/src/ports.rs`. |
| **an existence** | "no code under `src/` uses that crate"; "the file is not on `main`" | A bounded, anchored search, plus the ref it was run on. Existence claims are the ones a merged PR most often leaves behind. |

What makes a claim checkable:

- **Name the tree.** `docs/rfc/RFC-SERIES-MAP.md` §8 requires a reference commit and branch; a claim
  without one describes whenever it was read. `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` states its commit
  at the top for exactly this reason.
- **Name the command when the claim is a measurement.** A count or an existence claim travels with
  the command that produced it; `docs/WAY-OF-WORKING.md` §8 requires the command, its exit code and
  its whole output in the PR body, not a summary.
- **Say what the command proves, no more.** PR #55 is the cautionary case: an unanchored grep for
  the crate name could not see the claim because the claim was prose, and the narrower exhaustive
  pattern ("no code under `src/` used it") was the one that was true. A claim that overstates its
  grep is false in the same way a gate that exits 0 while reporting problems is false.
- **Mark a deliberate dead citation visibly.** A path that is intentionally not in this tree (a
  repository described but not vendored, a generated file) ends its line with
  `<!-- check-docs: intentional-dead-citation -->`; the marker is printed on every run and is
  refused when the cited file still exists (`scripts/check-docs.py`, check C3).

## 2. Changing a decision: grep every statement of it

Before editing, search the whole document — and the register or index that cites it — for every way
the old decision is stated: its number, its name, the count it implies, the vocabulary it introduced.

```bash
# bounded to source and docs; never an unbounded recursive scan from the repository root
grep -rn --exclude-dir={.git,target,node_modules,dist} "thirteen\|13 kinds" docs/rfc/RFC-002-canonical-ir.md
```

Why the whole document and not the assigned row: in PR #68 the worker was asked to fix two places
and found them because it read the section around the assigned row; in PR #70 the remaining ten
references were named explicitly in the PR body as "the next pass", and the PR said out loud that
until they land the document as a whole is still not coherent. A corrected sentence six words from
an uncorrected copy of the same claim is how a reader learns to distrust the whole amendment
(PR #55).

**Anchor the pattern.** PR #55 also shows the trap: the unanchored form matched the prose that
discusses the removal, which is legitimate and must stay. A grep whose hits include the discussion of
the change is not a clean grep; make the pattern specific enough that a hit means the claim.

## 3. The three groups every hit falls into

Each hit gets exactly one treatment, and confusing them is the error:

1. **Must be reconciled.** A live instruction, plan, row or contract sentence that now says
   something the decision no longer says. Fix it in the same change. In PR #68, `IR-5` said "relation
   core of 13" as a plan, so it was rewritten to build the core of six plus the extended tier.
2. **Deliberate history that must stay.** A measurement, a dated amendment, or an original sentence
   this repository does not retro-edit. Close it with a dated note beside it; never delete it and
   never flip its verdict. In PR #68, row 03 of RFC-002 §14.1.1 stays `violated` "because it was
   violated when it was measured"; in ADR-031 the crate table row still reads `application, models,
   domain` because an accepted ADR is not rewritten. The `authority` skill owns that invariant.
3. **Still true because it describes the vocabulary rather than the target.** The word "thirteen"
   remains in RFC-002 §8.3 five times after PR #70: three are original sentences that cannot be
   deleted, two are paragraphs describing the thirteen-name relation vocabulary rather than the
   six-kind core. A hit here is not stale; it is precise about a different thing, and it stays
   unedited.

A hit that fits none of the three is a fourth thing: a claim nobody can classify yet. That is not a
licence to leave it — it means the decision is not fully stated, and the change is not finished until
every hit has a home.

## Exit condition

```bash
grep -rn --exclude-dir={.git,target,node_modules,dist} "<the old statement>" <bounded paths>
```

The grep comes back **empty**, or **every hit is attributed to one of the three groups above** — and
the attribution is in the change itself: the command, its output, and one line per hit naming its
group and its treatment. A PR that says "the rest is history" without the grep has not shown
anything. `python3 scripts/check-docs.py` covers only part of this (register parity, duplicated ids,
`path:line` citations); the prose claims are classified here and verified by reading the tree.
