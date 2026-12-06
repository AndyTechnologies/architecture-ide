# Documentación legacy — prototipo Tauri/React

> **Estado: OBSOLETO como especificación.** Se conserva sólo como referencia histórica.
> Para cualquier trabajo actual manda `kit/`, en particular [`kit/docs/DECISIONS.md`](../../kit/docs/DECISIONS.md).

Esta carpeta contiene la documentación del prototipo previo (Tauri v2 + React 19) más sus ADR
(`ADR-001` … `ADR-026`). El kit maestro de proyecto reemplaza la base de producto: fork de Zed/GPUI
sobre Rust, con un motor de arquitectura independiente comunicado por gRPC (`D02`–`D05`).

## Qué quedó declarado obsoleto

| Documento / decisión legacy | Estado | Lo que manda ahora |
|---|---|---|
| `bible/PROJECT_BIBLE.md` — "no es un editor de código tradicional", editar nunca será objetivo | Obsoleto | `kit/docs/DECISIONS.md` → `D01` (IDE completo) |
| `bible/DECISIONS.md` → `ADR-002` (React/Tauri como aplicación final) | Obsoleto | `kit/docs/DECISIONS.md` → `D02` |
| `bible/DECISIONS.md` → símbolos fuera del MVP | Obsoleto | L3 entra en V1 (`D06`) |
| `bible/DECISIONS.md` → prohibición de editar/refactorizar desde diagramas | Obsoleto | `D14` (refactor vía Zed/LSP) |
| `bible/INDEXING_AND_LANGUAGE_ADAPTERS.md` — pipeline Tree-sitter propio | Superado | `kit/docs/CODEGRAPH_INTEGRATION.md` (`D18`, `D19`) |
| `bible/GRAPH_LAYOUT_AND_UI.md` — canvas React Flow | Superado | `kit/docs/DIAGRAMS_AND_LAYOUTS.md` (`D12`) |
| `bible/DATA_PERSISTENCE_AND_IPC.md` — SQLite aceptado, Tauri Channels | Superado | `kit/docs/PERSISTENCE.md`, `D20`/`D21` (**pendientes**) |
| `bible/phases/*`, `PHASE-00-IMPLEMENTATION-REPORT.md` | Histórico | `kit/docs/ROADMAP.md` (Fase 0 = forks, pins, licencias) |

> **Atención — numeración duplicada de ADR.** En esta carpeta conviven **dos series de ADR con los
> mismos números y contenido distinto**:
>
> - el **registro** de `bible/DECISIONS.md` (`ADR-001` … `ADR-026`), que es el que se cita en la tabla de arriba;
> - los **archivos** `bible/decisions/ADR-00*.md` (`ADR-001-product-boundary`, `ADR-002-canonical-domain-graph`,
>   `ADR-003-static-language-adapters`, `ADR-004-deterministic-snapshot`, `ADR-005-bounded-parallel-sessions`,
>   `ADR-006-config-and-index-persistence`, `ADR-007-renderer-independent-layout`), que están **corridos**
>   respecto del registro: el archivo `ADR-002` corresponde al `ADR-003` del registro.
>
> Toda cita a `ADR-xxx` debe decir a qué serie pertenece. Sin eso, dos personas discuten sobre números
> distintos creyendo hablar de la misma decisión. Por eso ninguna de las dos series es autoridad.

## Qué sigue vigente

(referencias al **registro** de `bible/DECISIONS.md`)

- `ADR-024` — no fabricar relaciones de índice con IA. **Vigente.**
- `ADR-003`/`ADR-004` — grafo canónico como concepto lógico estable. **Vigente**; su persistencia física sigue abierta.
- `ADR-016` — imports no resueltos/ambiguos se vuelven warnings, sin aristas inventadas. **Vigente** y compatible con el kit.
- Contrato de determinismo de `bible/DETERMINISM_AND_SNAPSHOTS.md`. **Vigente como referencia** de comportamiento esperado.
- `ADR-017` (`.archide.ignore`) y `ADR-019` (workspaces concurrentes): el kit **no se pronuncia**. No son autoridad, pero tampoco están derogadas: si se retoman, se documentan como decisión nueva en `kit/docs/DECISIONS.md`.

## Qué se migra y qué no

Según [`kit/docs/LEGACY_MIGRATION.md`](../../kit/docs/LEGACY_MIGRATION.md):

**Se migra:** grafo canónico, evidencia, identidades lógicas, estados de resolución, determinismo
(`BTreeMap`), fixtures de parsing/manifest con sus tests, y el conocimiento de UI/UX de diagramas.

**No se porta:** comandos Tauri, adaptadores IPC, React/Vite, modelos TS del frontend, diseño del
flujo desktop, las reglas viejas de "no editar desde diagramas", la exclusión de símbolos en V1 ni
los structs duplicados de parser/indexer.

## Regla

Nada de esta carpeta es autoridad. Si hay conflicto con `kit/`, gana `kit/`. No se edita para
"actualizarla": si una idea de acá vuelve a ser válida, se documenta como decisión nueva en
`kit/docs/DECISIONS.md`.
