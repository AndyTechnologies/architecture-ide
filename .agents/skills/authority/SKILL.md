---
name: authority
description: "How to decide which document governs a change: the repository's order of authority, why a merged PR is not an accepted document, how an accepted decision is amended without being rewritten, and why a document can be true to its source while false to the tree. Use when taking or changing an architecture, product or contract decision, or when two documents disagree."
---

# Authority

**Rule:** a change is authorized by the document the repository's own order names as the owner of
that area, read at the status its own header declares — not by recency, not by the code, and not by
what was agreed in a conversation.

## 1. Which document governs

The order is `AGENTS.md` §2, and it is not a preference list: it is the citation order, top down.

1. `proto/architecture/v1/*.proto` — the business contract and its single source (`proto/README.md`).
2. `docs/rfc/RFC-001-refactor-grpc.md` and `docs/rfc/f0.2/*` for transport, layers and the crate
   graph; `docs/rfc/RFC-002-canonical-ir.md` for the IR; the rest of `docs/rfc/RFC-0*.md` for the
   area `docs/rfc/RFC-SERIES-MAP.md` §3 assigns it. RFC-001 is `Accepted` for F1..F7 only
   (§13.5), and a `Proposed` RFC governs design and authorizes no implementation.
3. `docs/bible/DECISIONS.md` plus `docs/bible/decisions/`. From ADR-030 onward file and row share an
   identifier; ADR-001..007 number differently from the rows, so cite the file path. The vocabulary
   of layers is `docs/LAYERS.md` §2–§3, while the edges stay owned by RFC-001 §6.2, ADR-031 and
   `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3 — two separate citations on purpose (`docs/LAYERS.md` §7).
4. `odd/tasks/*.md`, 5. `CONTRIBUTING.md`, 6. `docs/PRODUCT_BOUNDARY.md`,
7. `docs/WAY-OF-WORKING.md`. `docs/bible/ROADMAP.md` governs product phases and release only.

Two rules make that order usable:

- **A named area has exactly one owner** (`docs/rfc/RFC-SERIES-MAP.md` §3). A document that needs a
  change in another column records a conflict request; it does not settle it locally.
- **At the same level, the document that records a dated amendment with a citable log entry wins.**
  An amendment outside the RFC, registered in `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3 and the log
  because `RFC-SERIES-MAP.md` §5.5 forbids rewriting the RFC in place, is how a level-3 change
  reaches a level-2 document without editing it.

`AGENTS.md` §5 also lists documents that are read but never cited as authority
(`docs/ARCHITECTURE.md`, `docs/bible/DOMAIN_MODEL.md`, the phase implementation reports): what exists
only there is not binding.

## 2. Status lives in the header, and a merged PR is not a document

`CONTRIBUTING.md` §1 owns this rule. Read the artifact's own status field and nothing else: the
conversation around it, the issue where it was discussed and the code that already exists do not say
whether it is authorized. **A merged pull request is not an accepted document** — they are two acts
with different owners, and the second can arrive after the first or never arrive. "As we agreed"
authorizes nothing.

The reason is this repository: code that lands before its design forces the design to resemble the
code, and from then on the document stops being the decision and becomes its description. A
repository that derives authority from what is already in the tree cannot reject anything.

## 3. An accepted decision is amended, never rewritten

`CONTRIBUTING.md` §2 and `docs/rfc/RFC-SERIES-MAP.md` §5 own this. The mechanism is a conflict or
amendment entry that names the upstream document, the section, the exact claim contradicted, the
replacement and the consequence. A silent override, a paraphrase that quietly changes meaning and
"as discussed" are not amendments.

The observable form, as this repository actually does it: **the original sentence stays where it is,
and a dated note is written beside it.** The worked example is ADR-031 — its crate table row still
reads `application, models, domain` "because this repository does not retro-edit an accepted ADR",
and the dated amendment of 2026-12-09 sits below the table stating that the `models` half was
removed (`docs/bible/decisions/ADR-031-layered-architecture-and-core-isolation.md`). The same file
shows the other half of the convention: a correction may be added inside a bullet with its date
("**Corrected 2026-12-08:** the 'six crates' half stands and the 'depends on all six' half is
false"), never by deleting what the bullet said.

A measurement follows the same rule and is easier to get wrong: **a measurement is closed, not
corrected.** PR #68 left the verdict `violated` on a row that was violated when it was measured and
added a dated note that the binding text had been superseded; flipping the verdict would have
rewritten what the tree said. Only the owner amends; everyone else proposes and stops.

## 4. True to its source, false to the tree

A document can be faithful to what it read and wrong about this repository. The recorded case is
`docs/codegraph-vendored-subset.md`: it said of itself that every build claim was a reading of
manifests, not a compile result, and the later spike (`docs/rfc/f0.2/CODEGRAPH-COMPILATION-SPIKE.md`
§5) confirmed some claims and corrected others — an upstream manifest comment said 27 parsers where
the tree has 38. Neither document was careless; one described its source, the other measured the
tree.

Two consequences bind a citation:

- **State the tree the claim describes.** `docs/rfc/RFC-SERIES-MAP.md` §8 requires every document to
  state its reference commit and branch "so no reader has to guess which tree a claim describes". A
  claim with no reference commit is a claim about whenever it was read.
- **Only `path:line` can be checked mechanically.** `python3 scripts/check-docs.py` resolves
  citations and register parity; prose about repository state (a file "not on main", a branch, a
  merge, an issue body describing an older tree) is explicitly outside it
  (`scripts/check-docs.py`, "What it does not check"). Those claims are decided in review against
  the tree, and the `claims` skill says how to write them so they can be.

## Why

Because the alternative is already documented here: the five contradictions named in `AGENTS.md` §5
are cases where a document kept asserting something the tree had changed or the tree had authorized
something the document never accepted, and each was answered with the code plus a dated note in the
owning document — never a silent edit from below. A decision anyone can edit from underneath decides
nothing, and the next reader cannot tell what was approved from what someone wished had been approved
(`CONTRIBUTING.md` §2).

## Exit condition

Every claim the change touches either cites its governing document, or says **"none, and why"** — and
a reviewer can verify all three of these from the diff and the tree:

1. **Each changed claim names its owner** by document and section (`RFC-002 §8.7`, `ADR-031`,
   `docs/LAYERS.md` §3), or states "none, and why" in the same field where the choice was made.
2. **The cited document's own header authorizes it** — read the status line, not the PR that merged
   it. `Proposed` authorizes no implementation, and a row's state is not the file's state unless the
   file says so.
3. **No accepted document was rewritten in place** — `git diff` on an accepted RFC or ADR shows
   additions (dated notes, amendments) and no modified original sentence; a deletion or a rewritten
   verdict is the failure, even when the new text is the more accurate one.
