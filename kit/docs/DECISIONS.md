# Registro de decisiones — estado 2026-12-06

**Aprobada** = elección confirmada por el usuario; **pendiente** = propuesta discutida pero no elegida. Las decisiones se referencian como `Dxx` para evitar confusiones con los ADR del proyecto Tauri anterior.

| ID | Estado | Decisión |
|---|---|---|
| D01 | Aprobada | IDE completo: editor, terminal, Git, debugger, extensiones y grafos. |
| D02 | Aprobada | Fork de Zed; Rust/GPUI, reemplazando el prototipo Tauri/React como base de producto. |
| D03 | Aprobada | Architecture Engine como proceso Rust independiente. |
| D04 | Aprobada | gRPC + Protocol Buffers entre Zed y motor. |
| D05 | Aprobada | Un motor por instancia del IDE, múltiples workspaces con aislamiento de sesión. |
| D06 | Aprobada | Grafo semántico por niveles L1-L3 V1; análisis profundo L4 en V2+. |
| D07 | Aprobada | Extracción sintáctica Tree-sitter + enriquecimiento semántico LSP. |
| D08 | Aprobada | LSP híbrido: proveedor Zed si disponible y stand-alone si no, evitando servidores duplicados. |
| D09 | **Revisión abierta** | RAM + SQLite se aprobó antes de escoger fork CodeGraph; RocksDB obliga a revisar detalle físico. |
| D10 | Aprobada | Indexación incremental por archivo con invalidez de dependientes, validada contra full rebuild. |
| D11 | Aprobada | Consultas tipadas reutilizables y proyecciones especializadas, también para agentes. |
| D12 | Aprobada | Renderizado híbrido GPUI: nodos ricos + canvas/conexiones simplificadas. |
| D13 | Aprobada | Motor de layouts en proceso Architecture Engine; entrega de posiciones por gRPC. |
| D14 | Aprobada | Navegación bidireccional y refactorizaciones seguras iniciadas desde diagramas. |
| D15 | Aprobada | Agentes con análisis, planificación y programación supervisada. |
| D16 | Aprobada | Gentle Shell nativo mediante RPC; no reemplazar configuración de Gentle AI; conservar ACP para otros. |
| D17 | Aprobada | Contexto híbrido/progresivo, preferir reutilizar CodeGraph y Engram antes que duplicarlos. |
| D18 | Aprobada | Priorizar reutilización de CodeGraph nativo en Rust (`codegraph-ai/CodeGraph`). |
| D19 | Aprobada | **Fork de CodeGraph** como base del motor, no crate inyectado ni segundo servidor sin modificaciones. |
| D20 | Pendiente | Persistencia: A RocksDB índice + SQLite preferencias; B migrar índice a SQLite; C duplicar grafos (desaconsejada). |
| D21 | Pendiente | Modelo físico de grafo público: proyección tipada lógica vs copia materializada; probar antes de decidir. |
| D22 | Pendiente | Política definitiva de contratos y cambios semánticos (versiones, compatibilidad y plugins de análisis). |

## Decisiones sustituídas respecto al repositorio viejo

- `docs/bible/PROJECT_BIBLE.md` anterior decía que no era editor fuente: **obsoleto**.
- ADR anterior sobre React/Tauri como aplicación final: **obsoleto**.
- Símbolos pospuestos fuera del MVP: **obsoleto** (L3 está en V1).
- Prohibición de editar/refactorizar desde diagramas: **obsoleta**; se permite a través de Zed/LSP.
- La regla de no usar IA para fabricar relaciones de índice sigue vigente.
- El grafo canónico sigue siendo un concepto lógico estable, aunque aún debe decidirse si necesita persistencia separada de CodeGraph.

## Próxima decisión recomendada

Aprobar D20 antes de crear migraciones de BD. Mientras tanto, el primer vertical slice puede usar el almacenamiento existente de CodeGraph y un estado visual temporal sin comprometer una segunda BD.

## Regla ADR

Toda modificación de stack, contrato público, esquema persistente, licencia o mecanismo de permisos exige decisión escrita. Las implementaciones pequeñas que respeten estas decisiones pueden avanzar sin aprobación adicional.
