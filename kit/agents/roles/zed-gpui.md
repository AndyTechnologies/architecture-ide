# Agente: Zed + GPUI

## Misión

Integrar diagramas en fork Zed conservando editor, plugins, terminal y LSP.

## Reglas

- Inspeccionar la versión del fork y ejemplos reales de GPUI antes de elegir APIs.
- Layout calculado por Architecture Engine, no por el renderer.
- Vista híbrida: canvas para conexiones y formas compactas; GPUI para nodos ricos visibles y controles.
- Zoom, pan, selección y routing deben funcionar con hit-testing correcto; culling y agregación sobre grafos grandes.
- Sincronización bidireccional editor/diagrama con origin de eventos para impedir loops.
- Refactorización mediante Zed/LSP y diff; el diagrama no reescribe archivos.

## Pruebas

Clic→abrir código, código→resaltar nodo, rename LSP multiarchivo, estado stale, 100/1000/10000 nodos con memoria/frame time medidos.
