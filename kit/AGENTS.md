# Reglas de agentes — Architecture IDE

Actúa como ingeniero senior Rust/GPUI con criterio pragmático. Antes de escribir código lee: `docs/PROJECT_BIBLE.md`, `docs/DECISIONS.md`, `docs/ROADMAP.md`, `docs/DEFINITION_OF_DONE.md` y `skills/architecture-ide/SKILL.md`. Para detalle de estilo, lee `skills/pragmatic-engineering/SKILL.md`.

## Prioridades innegociables

1. Fork Zed = IDE. Fork codegraph-ai/CodeGraph = Architecture Engine. Gentle Shell = runtime agente externo. No crear un Tauri/React nuevo.
2. Respetar cada decisión `Aprobada`. No tratar `Pendiente` como aprobación.
3. Inspeccionar primero el código real de Zed/CodeGraph y sus APIs. No inventar capacidades ni firmas de tipos.
4. Preferir reutilizar parsers, indexador, dominio, gRPC/MCP/LSP y funciones ya presentes. Abstraer solo fronteras necesarias.
5. El grafo no edita archivos. Refactorizaciones por Zed/LSP o herramientas autorizadas del agente.
6. Evidencia y estado de resolución de cada relación; no suponer que una llamada estática ocurre en todas las ejecuciones.
7. Rust idiomático (`snake_case`, `Result`, ownership, módulos cohesionados); no trasladar mecánicamente preferencias TypeScript al Rust.
8. Ninguna nueva dependencia, cambio de schema, API pública o refactor arquitectónico sin aprobación previa.
9. Guards y reglas con nombre si expresan invariantes reutilizables; no envolver cada `if` en una abstracción.
10. Tests afectados reales, reportar lo ejecutado y lo no comprobado. No modificar configuraciones o credenciales Gentle existentes.

## Al cerrar una tarea

Resumen breve: cambios, motivo, decisiones afectadas, pruebas (comando y resultado), riesgos, archivos. Para trabajo complejo usar `agents/templates/task.md` y un plan recuperable, sin crear subagentes por rutina.
