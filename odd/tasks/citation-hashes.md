# citation-hashes — every line citation carries the hash of what it expects to find

Issue: #82. Branch: `feat/citation-hashes`.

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
| T1 | S1-S5, S7 | `scripts/check-docs.py` parses and verifies the hash; an emit mode produces the hashes; tests in `scripts/check_docs_test.py` | — |
| T2 | S6, S8 | the backfill across the resolvable citations, in one commit, after #83 and #84 merge | — |
| T3 | S7 | enforcement: a citation without a hash becomes a finding | — |

## Log

L1. «Vale, para el nuevo hueco del Gate: cada cita a una linea, debe llevar el hash del contenido que espera que este en dichas lineas, asi el gate comrpueba si existen esas lineas, y si el contenido hasheado coincide con el hash declarado.»

L2. El hueco medido: C3 verifica que la línea exista, no qué hay en ella. Caso 1, `Cargo.toml:17` cayó dentro del bloque de comentario de la retirada y la cita siguió resolviendo. Caso 2, más grave: la PR #81 insertó 60 líneas en RFC-001 y las 254 citas siguieron resolviendo, apuntando quién sabe a qué.

L3. Backfill completo elegido por el usuario el 2026-12-10, entre tres opciones (completo, por documentos, sólo nuevas).