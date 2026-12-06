# Migración desde el repositorio Tauri anterior

Repo existente: https://github.com/AndyTechnologies/architecture-ide

La base actual de ese repo es Tauri v2/React 19/TS/Rust y su Biblia v1 describe expresamente un visor **sin edición del código fuente**. Ese enfoque fue reemplazado durante la planificación: ahora el producto final es un **fork de Zed**.

## Migrar selectivamente

- Conceptos de grafo canónico, evidencias, identidades, estados de resolución, BTreeMap determinista.
- Fixtures de parsing, análisis de manifests y tests si siguen siendo valiosos.
- Conocimientos de UI/UX de diagramas, no el frontend React.
- Guías de arquitectura y ADR previos como referencia histórica, nunca como instrucciones superiores a `docs/DECISIONS.md` actualizado.

## NO portar automáticamente

- Tauri commands, adaptadores IPC Tauri, React/Vite, modelos frontend TypeScript, diseño de flujo de escritorio.
- Reglas antiguas que prohíben editar código y excluyen símbolos de V1.
- Estructuras duplicadas de parser/indexador si CodeGraph las ofrece.

## Cómo conservar historial

No borrar de inmediato el viejo repo. Archivarlo en una rama/tag `legacy-tauri`, abrir repositorios Zed/CodeGraph separados y enlazar documentación histórica. Evitar mover el repositorio original sobre el fork Zed sin una estrategia de historial compatible.
