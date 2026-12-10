# project-skills — AGENTS.md como índice y micro-contratos por contexto

Feature branch: `docs/project-skills`. Issue: #72.

## Specs

**S1.** `"Quiero que en AGENTS.md solo haya una seccion con el contexto del proyecto, y una tabla listando las "skills" o documentos a leer segun que funcionalidad se va a hacer."`

**S2.** `"De esta forma el leer 'docs/WAY-OF-WORKING.md' deja de ser opcional, y pasa a ser micro-contratos definidos por contexto."`

**S3.** `"Ceremony: el contrato y ceremonia necesarios para antes de proceder a diseñar o implementar nada, mediante una issue con sus etiquetas declaradas segun el estado. Cada issue trae consigo una o varias PR."`

**S4.** `"CleanRepo: cuando se termina de trabajar en una rama, es decir: la pr se subio y mergeo, debes preguntarle al usuario explicitamente si quiere eliminar la rama de dicha PR, para mantener la hergonomia del repositorio."`

**S5.** `"VerifyDocumentation: el contrato y ceremonias necesario para que una PR que toca documentacion, pase. Usando los scripts de verificacion, y haciendo ademas una verificacion de los problemas comunes."`

**S6.** `"quiero tambien tu opinion sobre crear un agente, no agente en plan pi/opencode, sino como gentle-worker, gentle-verify, etc... entiendes? un agente especifico para ciertas tareas, y que enlacemos mediante el AGENTS.md y alguna skill? Quiero mejorar la DX con IA, de forma tal que dos agentes trabajen bajo el mismo paraguas de skills y sub-agentes."`

**S7.** Cada skill declara **trigger** y **condición de terminado observable**. Una skill cuya condición de terminado no se puede chequear no se crea.

**S8.** Siete skills, sin vendorizar ninguna, decidido el 2026-12-10: `ceremony`, `authority`, `claims`, `verify-documentation`, `crate-gates`, `worktree`, `clean-repo`.

**S9.** Dos agentes, decidido el 2026-12-10: `docs-writer` (herramientas restringidas: no toca Rust, no commitea) y `claims-auditor` (read-only, contexto fresco).

**S10.** Los artefactos son **inglés**; las respuestas y `README`/`WAY-OF-WORKING`/`LAYERS` siguen en español.

## La tabla de ruteo — el contenido exacto de AGENTS.md §2

| Si vas a… | Leé | Terminado cuando |
| --- | --- | --- |
| declarar trabajo nuevo, o empezar a diseñar o implementar | `ceremony` | el PR dice issue #, etiquetas, hash de `main` y el documento que lo gobierna |
| tomar o cambiar una decisión de arquitectura, producto o contrato | `authority` | cada afirmación tocada cita su documento, o dice "ninguno, y por qué" |
| cambiar una decisión, un número o una membresía que otro documento ya afirma | `claims` | el `grep` de la afirmación vieja, vacío o atribuido por grupo |
| tocar cualquier `.md`, `.proto` o comentario de contrato | `verify-documentation` | `python3 scripts/check-docs.py` exit 0 y la clasificación de cada afirmación |
| correr cualquier test, build, lint o formato | `crate-gates` | los comandos exactos y su resultado observado, con `-p` |
| lanzar un writer, o trabajar en paralelo | `worktree` | `git rev-parse` del worktree es la base buscada, con `fetch` previo |
| terminar: la PR se mergeó | `clean-repo` | el usuario respondió sobre la rama, y el estado quedó registrado |

## Tasks

| ID | Spec | Ruta | Commit |
| --- | --- | --- | --- |
| T1 | S1, S2 | AGENTS.md reescrito como índice: §1 contexto del proyecto, §2 la tabla de ruteo | — |
| T2 | S3, S7 | `.agents/skills/ceremony/SKILL.md` | — |
| T3 | S7 | `.agents/skills/authority/SKILL.md` | — |
| T4 | S7 | `.agents/skills/claims/SKILL.md` | — |
| T5 | S5, S7 | `.agents/skills/verify-documentation/SKILL.md` | — |
| T6 | S7 | `.agents/skills/crate-gates/SKILL.md` | — |
| T7 | S7 | `.agents/skills/worktree/SKILL.md` | — |
| T8 | S4, S7 | `.agents/skills/clean-repo/SKILL.md` | — |
| T9 | S6, S9 | `.agents/agents/docs-writer.md` + `claims-auditor.md` | — |
| T10 | S1, S7 | `scripts/check-skills.py` + su test: toda skill tiene frontmatter, la tabla lista todas, sin huérfanas | — |

## Log

L1. «vale, ahora quiero definir un conjunto de skills del proyecto, que tanto yo como Luis utilicemos, y que AGENTS.md pase de ser un documento gigante que va creciendo junto con las reglas del proyecto, a un indice con un contexto minimo del proyecto. Quiero que en AGENTS.md solo haya una seccion con el contexto del proyecto, y una tabla listando las "skills" o documentos a leer segun que funcionalidad se va a hacer. De esta forma el leer 'docs/WAY-OF-WORKING.md' deja de ser opcional, y pasa a ser micro-contratos definidos por contexto. Lista de skills minimas a crear: - Ceremony… - CleanRepo… - VerifyDocumentation… Estas son ideas iniciales, no pretenden ser skills por si mismas, ni reflejar los nombres finales de las skills o su cantidad. Con estos ejemplos ya debes de entender lo que quiero hacer. Ademas ten en cuenta todos los problemas que hemos tenido, y si necesitas vendorizar alguna skill que tenga en local pero que resultaria util para el proyecto, dimelo y lo apruebo o no. Ademas de estas ideas, quiero tambien tu opinion sobre crear un agente… Quiero mejorar la DX con IA, de forma tal que dos agentes trabajen bajo el mismo paraguas de skills y sub-agentes. En paralelo, ve analizando el #30 y lo que dices que nos falta del `el manifiesto de afirmaciones resueltas`.»

L2. Decisiones del 2026-12-10: **siete skills** (no cinco, no tres), **ninguna vendorizada**, **dos agentes**. El criterio que las separa: una skill es conocimiento; un agente es contexto + superficie de herramientas, y sólo se crea cuando hace falta aislamiento o restricción.

L3. **Restricción medida:** los agentes viven en `~/.pi/agent/agents/<nombre>.md` — nivel usuario. Pi no descubre agentes desde el repositorio. Las definiciones se versionan en `.agents/agents/` y se instalan con un paso documentado; sin él, Luis no las recibe.
L4. **#74 mergeada** (`309ae36`), #72 cerrada. `AGENTS.md` en 34 líneas, siete skills, dos agentes, `check-skills.py` en verde con 17 tests.

L5. **`clean-repo` aplicada, y encontró un hueco en sí misma.** El usuario eligió borrar la rama en las dos partes. Verificado antes de borrar: `git diff` del árbol de la rama contra `main` no mostraba pérdida —los cuatro paths del PR están en `main`, y la única diferencia era `RFC-002`, que es #71— y los cuatro commits no son ancestros porque el merge fue squash.

   **El hueco:** `clean-repo` dice "nunca `-D` para pasar por encima de una negativa que la regla existe para evitar". Con squash merge, `git branch -d` se niega **siempre**, y esa negativa no significa trabajo sin mergear. La skill tiene que distinguir las dos negativas: la que significa commits huérfanos, y la que significa "el historial difiere porque el merge fue squash". Se cierra verificando el árbol, no el historial.
