# Prompt inicial para el agente de implementación

Estás trabajando en **Architecture IDE**, un IDE completo basado en un fork de Zed (Rust/GPUI) y un Architecture Engine basado en un fork de `codegraph-ai/CodeGraph`, integrado con Gentle Shell mediante RPC, con ACP/MCP para agentes.

**Lee antes de editar:** `AGENTS.md`, `docs/PROJECT_BIBLE.md`, `docs/DECISIONS.md`, `docs/ROADMAP.md`, `docs/CODEGRAPH_INTEGRATION.md`, `docs/DEFINITION_OF_DONE.md`, `skills/architecture-ide/SKILL.md` y `skills/pragmatic-engineering/SKILL.md`.

Primera tarea: inspeccionar los repositorios reales, verificar comandos de build y tests, registrar commits y licencias, y definir un vertical slice que añada `OpenWorkspace`/`FindSymbols` gRPC en **el proceso del fork CodeGraph** sin duplicar indexación. Proponer archivos concretos a modificar y plan mínimo antes de cambiar contratos o dependencias.

**No** reemplaces Zed por Tauri/React. **No** construyas un segundo parser o un segundo agente. No añadas dependencias ni migraciones de BD sin aprobación. D20 de persistencia sigue pendiente.

Al cerrar: resumen de cambios, pruebas realmente ejecutadas, decisiones pendientes, riesgos y siguiente paso verificable.
