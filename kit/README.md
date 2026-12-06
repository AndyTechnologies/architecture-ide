# Architecture IDE — Kit maestro de proyecto

**Estado:** diseño aprobado + scaffolding de referencia. **Fecha:** 2026-12-06.  
**Idioma de los documentos:** español. **Stack:** Zed/GPUI + Rust + fork de CodeGraph + Gentle Shell.

Este kit consolida las decisiones tomadas y deja material listo para entregar a un agente de programación. **NO es un IDE compilado ni incluye los gigantescos repositorios fuente de Zed y CodeGraph**. Incorpora contratos, estructura de trabajo, reglas de agentes, código Rust independiente, ejemplos de configuración, pruebas y scripts para obtener las fuentes originales en tu entorno. No se han creado forks ni enviado commits a GitHub.

## Por dónde empezar

1. `START_HERE.md` — pasos concretos y qué funciona ahora.
2. `docs/PROJECT_BIBLE.md` — visión, límites y arquitectura completa.
3. `docs/DECISIONS.md` — decisiones aprobadas y asuntos abiertos, sin mezclar ambas cosas.
4. `docs/ROADMAP.md` — fases verificables y orden de implementación.
5. `AGENTS.md` + `skills/architecture-ide/SKILL.md` — reglas para Gentle Shell / otros agentes.
6. `contracts/proto/architecture/v1/architecture.proto` — borrador de API gRPC.
7. `starter/architecture-core/` — núcleo Rust mínimo independiente, con tests y un ejemplo. **No contiene todavía el motor CodeGraph**.
8. `scripts/bootstrap.sh --clone` — clonación voluntaria de Zed y CodeGraph para comenzar los forks locales.

## Esquema

```mermaid
flowchart TD
  UI[Architecture IDE: fork Zed + GPUI] <-->|gRPC + Protobuf| E[Architecture Engine: fork CodeGraph Rust]
  UI <-->|RPC JSONL| GS[Gentle Shell: agentes existentes]
  UI <-->|ACP| ACP[Otros agentes]
  GS <-->|MCP| E
  ACP <-->|MCP| E
  E --> CG[CodeGraph: parsing + indexación + grafo + consultas]
  E --> CORE[Extensiones: identidades estables + snapshots + proyecciones + layouts]
  E --> DB[(RocksDB existente)]
  UI --> SQL[(Preferencias/layouts: SQLite, pendiente)]
```

**Importante:** el reparto exacto de la persistencia entre RocksDB y SQLite **sigue pendiente de aprobación**. El diagrama muestra la candidata recomendada, no una decisión definitiva.

## Fuentes y estado real

- Zed: https://github.com/zed-industries/zed
- CodeGraph nativo Rust: https://github.com/codegraph-ai/CodeGraph
- Gentle Shell: https://github.com/Gentleman-Programming/gentle-shell
- Gentle Shell GPUI (referencia RPC): https://github.com/Gentleman-Programming/gentle-shell-gpui
- Pragmatic Engineering del usuario: https://github.com/pazos-dev/pragmatic-engineering
- Repositorio previo Tauri/React: https://github.com/AndyTechnologies/architecture-ide

La nueva base **no** se construye encima de Tauri/React. La lógica y documentación útil del prototipo anterior se migrará selectivamente tras revisar licencias y contratos.

## Contenido

- `docs/`: biblia, ADR, arquitectura, dominio, indexación, UML, agentes, seguridad, contratos, roadmap, pruebas, migración, riesgos y tareas.
- `agents/`: roles de ingeniería, prompts y plantillas de entrega.
- `skills/`: skills de proyecto y reglas pragmáticas adaptadas.
- `contracts/`: Protobuf y ejemplos de datos semánticos.
- `starter/`: biblioteca Rust independiente que demuestra identidades, invariantes y un layout de referencia (NO el layout definitivo).
- `config/`: configuraciones de referencia sin credenciales.
- `scripts/`: bootstrap seguro y validación estructural.
- `sources/`: procedencia y avisos de terceros.

## Criterio fundamental

No inventar análisis semántico: las relaciones deben estar sustentadas en código o lenguaje; `desconocido` no equivale a `falso`. No editar archivos desde el grafo. Las acciones de refactorización se ejecutan mediante Zed/LSP y requieren revisión según riesgo.
