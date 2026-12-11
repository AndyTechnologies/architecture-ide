# citation-hashes — every line citation carries the hash of what it expects to find

Issue: #82, closed by #96. Branches: `feat/citation-hashes` (#85), `feat/citation-hash-backfill` (#94),
`feat/citation-hash-enforce` (#96) — all three merged and deleted, local and remote; the record is L7.

## Specs

**S1.** A line citation carries the sha256 of the expected line content: `path:line@sha256:<16 hex>`. The gate hashes the live line and compares.

**S2.** Two failure modes are distinguished: the line does not exist (dead citation, what C3 already does) versus the line exists with different content (the content changed, and someone must decide whether the sentence still holds).

**S3.** The hash lives **inside the citation**, not in a sidecar file. A sidecar puts the expectation away from the sentence; inside, the citation documents itself.

**S4.** Algorithm sha256, stdlib, matching `scripts/claims.toml`. 16 hex characters. Normalisation: trailing whitespace stripped and nothing else, so a reformat counts as a change.

**S5.** It composes with `intentional-dead-citation`, which keeps meaning "the target does not exist on purpose". The hash means "the target exists and must say this".

**S6.** Full backfill in one script-generated commit, decided 2026-12-10: splitting it by document leaves the hole open exactly where it already hurt.

**S7.** After the backfill, a line citation without a hash is a finding. Before it, it is not.

**S8. Sequencing, decided 2026-12-10:** the backfill must not run while a PR that edits cited lines is open, because it would hash lines about to change. The capability lands first; the backfill runs once #83 and #84 are merged.

## Tasks

| ID | Spec | Route | Commit |
| --- | --- | --- | --- |
| T1 | S1-S5, S7 | `scripts/check-docs.py` parses and verifies the hash; an emit mode produces the hashes; tests in `scripts/check_docs_test.py` | `a74b7d3` on `feat/citation-hashes`, merged as PR #85 |
| T2 | S6, S8 | the backfill across the resolvable citations, in one commit, after #83 and #84 merge | `95b7bb6` |
| T3 | S7 | enforcement: a citation without a hash becomes a finding | `4cb6a9d` on `feat/citation-hash-enforce` |

T1's commit is not on this branch: it lives on `feat/citation-hashes`, which carried the
capability and merged as PR #85. T3 landed on this branch as `4cb6a9d`: a citation the gate
can pin and that carries no hash is a finding, and the commit that follows it touches the five
surfaces the change made false or incomplete — `docs/WAY-OF-WORKING.md` §8,
`scripts/backfill-citation-hashes.py`'s docstring, the `verify-documentation` and `claims`
skills, and this record — so the rule and the sentences about it are reviewable apart.

## Slice boundary

The slice is 983 authored changed lines against the ~400-line review budget in
`docs/WAY-OF-WORKING.md`, and it stays one commit anyway: S6 decided one script-generated
mechanical commit, because splitting the backfill by document leaves the hole open exactly
where it already hurt. 525 of those lines are `scripts/backfill-citation-hashes.py` itself;
the rest is one line changed per citation. T3 is the slice that followed, on `feat/citation-hash-enforce`.

## Log

L1. «Vale, para el nuevo hueco del Gate: cada cita a una linea, debe llevar el hash del contenido que espera que este en dichas lineas, asi el gate comrpueba si existen esas lineas, y si el contenido hasheado coincide con el hash declarado.»

L2. El hueco medido: C3 verifica que la línea exista, no qué hay en ella. Caso 1, `Cargo.toml:17` cayó dentro del bloque de comentario de la retirada y la cita siguió resolviendo. Caso 2, más grave: la PR #81 insertó 60 líneas en RFC-001 y las 254 citas siguieron resolviendo, apuntando quién sabe a qué.

L3. Backfill completo elegido por el usuario el 2026-12-10, entre tres opciones (completo, por documentos, sólo nuevas).

L4. Rebased onto `89ddc27` (#93) before this record, and the rebase is the finding: merging #93 added thirteen citations in `odd/tasks/h16-fixtures.md`, and re-running `scripts/backfill-citation-hashes.py` on the rebased branch pinned them, 254 -> 267. The backfill runs to zero unhashed, not to the count of the day it was written. Gate on `95b7bb6`, `python3 scripts/check-docs.py`, exit code 0: 290 citation(s) resolved, 267 with a content hash verified, 0 carrying no hash yet, 23 too large to pin, 0 finding(s), 3 marked deliberate citation(s), enforced.

L5. Junk finding. Commit `99ab758` had also committed five `.obsidian/` files, `.pi/rag/config.json` and `.pi/rag/rag.db`, a 12.8 MB binary. None of it is product: they are local editor and local tool state. They were dropped from the commit while staying on disk, and this unit adds the `.gitignore` rules that keep them out.

L6. T3 (S7) cierra el hueco que L2 midió: desde `4cb6a9d` una cita que el gate puede fijar y que no trae hash es un hallazgo con código de salida 1, y el contenido de las líneas citadas se compara contra el hash declarado (S1, S2). L2 queda como lo que fue, la medición de antes: el gate de ese día verificaba que la línea existiera y nada más. Sobre el árbol de esta rama, después del commit que corrige las frases, `python3 scripts/check-docs.py` sale 0: 290 citation(s) resolved, 267 with a content hash verified, 0 carrying no hash yet, 23 too large to pin, 0 finding(s), 3 marked deliberate citation(s), enforced.

L7. The three branches this issue left behind were removed on 2026-12-11, and that removal is the user's decision, not the agent's. `clean-repo` §2 exists so that a closed question — delete the local branch, the remote branch, or both — *is* the decision, and a branch deleted on the agent's own judgement is a decision nobody made. One question per branch, each answered "delete, local and remote".

What went, as the PRs left it:

- `feat/citation-hashes` (`a74b7d3`), PR #85, merged as `9ae8854`: local branch removed.
- `feat/citation-hash-backfill` (`d6fc87d` local, `3ce619b` remote), PR #94, merged as `68788bb`: local and remote removed.
- `feat/citation-hash-enforce` (`a0eecff`), PR #96, merged as `2afce2c`: local and remote removed, and the worktree `/home/andy/Proyectos/architecture-ide-t3` with `git worktree remove`.

Deletion was always the safe form — `git branch -d` locally, never `-D`, and `git push origin --delete <branch>` for the remote head (§3). The squash subtlety the next reader will trip over: two of the three were, by ancestry, "not merged to `HEAD`" while fully merged by content, because #85, #94 and #96 were squash-merged — the commit on `main` is a new commit carrying the change as one diff, so the branch tip is not an ancestor of it. That is exactly what `git branch -d` reported for those two, a warning that the branch was merged to its remote-tracking ref but not to `HEAD`, rather than a refusal; git judges ancestry, the PR merged content. `-D` was not reached for, because the safe form's refusal is the only thing that tells "content already on `main` by another commit" apart from "content about to vanish" (§3).

`3ce619b` will read as a vanished merge, so: it was PR #95 merged *into* `feat/citation-hash-backfill`, it lived on that branch alone, and deleting the remote head made it unreachable from `origin/main`. §3 named it before the deletion and the user, told what would become unreachable, accepted. Nothing was lost: the work T3 carries landed separately as `2afce2c`. There is nothing in that commit `main` does not have, and nobody needs to go looking for it.

State the deletions left, as observed:

```
$ git branch --list 'feat/citation-hash*'
$ git ls-remote --heads origin 'feat/citation-hash*'
$ git worktree list          # no architecture-ide-t3 entry
$ git rev-parse --short main
2afce2c                      # = origin/main
```

Both `--list` commands printed nothing, the worktree list carries no `architecture-ide-t3`, and `main` is at `2afce2c`. Issue #82 was closed by #96. After this entry, `python3 scripts/check-docs.py` exits 0: 290 citation(s) resolved, 267 with a content hash verified, 0 carrying no hash yet, 23 too large to pin, 0 finding(s), 3 marked deliberate citation(s), enforced — appending to the log shifted no citation any other document points into, so no re-pin was needed.