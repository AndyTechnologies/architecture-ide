# Sistema de agentes de trabajo

El runtime elegido es **Gentle Shell** y su configuración del usuario permanece fuera del repositorio. Estos archivos son roles e instrucciones portables, no definiciones que automáticamente registren agentes en Gentle Shell; la carga real depende de su versión y forma de configuración.

## Uso inmediato

Dar al agente principal `agents/prompts/00-inicio.md` junto a este proyecto; debe leer `AGENTS.md` y docs relevantes. Elegir un rol de `agents/roles/` según la responsabilidad, únicamente si el agente permite la composición de instrucciones y la tarea lo necesita.

## Roles

- `architecture-lead.md` — decisiones, invariantes, compatibilidad upstream.
- `codegraph-engine.md` — parsers, indexador, grafo, snapshots y gRPC.
- `zed-gpui.md` — renderer y navegación a código.
- `agent-integration.md` — Gentle Shell RPC, ACP, MCP y contexto.
- `quality-security.md` — tests, permisos, sandbox y benchmarks.

## Protocolo entre agentes

Toda delegación debe incluir alcance, código base/commit, archivos permitidos, contratos congelados, pruebas y criterio de entrega; no delegar cambios simultáneos sobre el mismo archivo. El agente principal integra y responde por los resultados. Preferir ejecución inline en tareas pequeñas.

## Sesiones y memoria

Engram es memoria contextual, no fuente de verdad del código. Antes de actuar, el agente contrasta recuerdos contra el código y la revisión del grafo. No guardes tokens ni permisos en archivos compartidos.
