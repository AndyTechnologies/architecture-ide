# reference-bases — re-measure RFC-001 and RFC-002 to a tree their citations exist in

Issue: #86. Base chosen: `2c3e1f2def2df53be9e89e68619d5da4fa7f2957` (current `main`).

## Specs

**S1.** RFC-001 and RFC-002 declare `Reference commit 33bb4eb`, which predates the six-crate split: `crates/` and `proto/` do not exist there. Between them they cite those paths 43 times.

**S2.** Both are re-measured to `2c3e1f2def2df53be9e89e68619d5da4fa7f2957`, which contains the paths they cite.

**S3.** The header row changes with a dated note, not silently: what it said, when, and why it moved. The original value stays visible.

**S4.** Every `path:line` citation in both documents is audited against the new base. A citation that does not name what its sentence says is corrected; the sentence is not.

**S5.** The four RFC-002 bare-filename ranges (`node.rs:68-76`, `node.rs:182-190`, `identifiers.rs:257-296`) are part of the audit: they name items at the old base and not at the new one.

**S6.** No prose is rewritten to make a citation fit. If narrowing makes a sentence false, it is reported, not edited.

## Tasks

| ID | Spec | Route | Commit |
| --- | --- | --- | --- |
| T1 | S1-S6 | RFC-002: header + audit of 27 citations and 4 bare ranges | — |
| T2 | S1-S6 | RFC-001: header + audit of 16 citations | — |

## Log

L1. «RFC-001 y RFC-002 citan crates/ pero declaran una base donde crates/ no existe. ¿Cómo lo resolvemos?» — el usuario eligió **re-medir a una base real** el 2026-12-10.

L2. Medido antes de decidir: `git cat-file -e 33bb4eb:crates` falla. RFC-006 (`63602fc`) y LAYERS (`68bd3de`) sí declaran una base con `crates/` y no necesitan nada.

L3. `DETERMINISM_AND_SNAPSHOTS` no declara base alguna. Queda fuera de este trabajo y se anota como deuda.