# AGENTS.md — reglas para agentes

Este repositorio tiene **dos capas que no son intercambiables**: una especificación vigente y un
prototipo legacy. Confundirlas es el error más caro que se puede cometer acá.

## Orden de autoridad

1. `kit/docs/*` — especificación autoritativa del producto.
2. `kit/contracts/proto/` — contrato gRPC (borrador).
3. `README.md` (raíz) — orientación.
4. `docs/legacy-tauri/**` — **sin autoridad**. Referencia histórica únicamente.

Ante cualquier conflicto gana `kit/`. No existe una "tercera opinión".

## Lectura obligatoria antes de tocar código

- `kit/AGENTS.md`
- `kit/docs/DECISIONS.md` (D01–D22; respetar el estado de cada una)
- `kit/docs/ROADMAP.md` (fases verificables)
- `kit/docs/LEGACY_MIGRATION.md` (qué material del prototipo se puede reutilizar)
- `kit/skills/architecture-ide/SKILL.md` y `kit/skills/pragmatic-engineering/SKILL.md`
- `kit/docs/DEFINITION_OF_DONE.md`

## Reglas duras

- **No se construye encima de Tauri/React.** `src/` y `src-tauri/` son el prototipo anterior
  (`D02`). Se migra lógica y documentación de forma selectiva; no se agregan features al frontend.
- **No inventar análisis semántico.** Toda relación debe estar sustentada en código o lenguaje.
  `desconocido` no equivale a `falso`.
- **El grafo no edita archivos.** Refactorizar es enviar una intención tipada a Zed/LSP, con diff y
  confirmación según riesgo.
- **Cambio de stack, contrato público, esquema persistente, licencia o permisos exige decisión
  escrita** en `kit/docs/DECISIONS.md` antes de implementar.
- **No declarar una fase completa porque los documentos existan.** Ver `kit/docs/ROADMAP.md`.

## Decisiones que bloquean implementación

`D09`, `D20`, `D21`, `D22` siguen abiertas. Sin `D20` no se crean migraciones de base de datos.
Mientras tanto el primer vertical slice usa el almacenamiento existente de CodeGraph y estado visual
temporal.

## Verificación del kit

```bash
cd kit && sha256sum -c MANIFEST.sha256
```

Si un hash falla, el kit fue modificado respecto de lo entregado: decilo explícitamente en vez de
"arreglar" el manifest.

## Memoria del proyecto

Engram está configurado para viajar por Git en `.engram/`. Flujo completo en
[`docs/ENGRAM.md`](docs/ENGRAM.md). Antes de terminar trabajo: `engram sync` y commitear el chunk.
