# Arquitectura técnica y límites

## Procesos

1. `architecture-ide`: fork Zed/GPUI. Es propietario del editor, buffers, LSP gestionados por Zed, UI, permisos de acciones y diálogo.
2. `architecture-engine`: fork CodeGraph Rust. Un proceso por instancia del IDE; varios workspaces. Conexión local gRPC autenticada. Puede servir MCP por el transporte original; no duplicar procesos ni modelos de embeddings sin una necesidad.
3. `gentle-shell --mode rpc`: proceso del runtime agente; conserva su configuración real y se conecta a la UI nativa mediante un adaptador del fork de Zed.
4. Otros agentes: ACP según soporte del agente y de Zed; exponer el grafo por MCP.

## Responsabilidades

| Subsystem | Contiene | No contiene |
|---|---|---|
| Zed/GPUI | UI, selección, scroll/zoom, eventos, diff, buffers, editor/LSP, workflow agente | análisis sintáctico canónico o base de grafos |
| CodeGraph upstream | parsers, grafo nativo, watchers, indexación, análisis actual, MCP/LSP | controles UI ni edición del editor |
| Extensiones de motor | IDs lógicos, snapshots verificados, proyecciones, layout, gRPC, coordinación de buffers | agentes LLM, UI GPUI |
| Gentle Shell | orquestación, subagentes, skills, memoria y edición por su runtime | fuente autoritativa del grafo arquitectónico |

## Diseño dentro del fork CodeGraph

Conservar el workspace Cargo original; añadir `architecture-core` para reglas puras y `architecture-grpc` para el servicio (nombres provisionales). El servidor original alojará ambos: sus transportes actuales y el nuevo gRPC. **No crear un proceso por crate**.

`architecture-core` produce un modelo público tipado con IDs estables. No tiene dependencia de GPUI ni transportes; referencia hechos normalizados de CodeGraph. El dominio público puede proyectarse a demanda sobre el grafo CodeGraph; no necesita otra copia física hasta que una medición lo justifique.

## Comunicación

- `OpenWorkspace`: devuelve identidad, versión y capacidades.
- `IndexBuffer`: contenido en memoria y versión; no escribe disco.
- `FindSymbols`, `GetProjection`, `GetLayout`, `AnalyzeImpact`: consultas limitadas, cancelables y versionadas.
- `WatchGraph`: stream de deltas; cliente detecta saltos de revisión y solicita resync.
- `SaveLayout`: posiciones manuales/anchors; solo datos visuales, con revisión esperada.

## Concurrencia

- Un contexto de workspace separado por raíz y configuración de confianza; claves no adivinables/efímeras por sesión para conectividad local.
- Work queues acotadas para parsing/layout y prioridades para consultas interactivas.
- Publicación de snapshot mediante reemplazo atómico; resultados calculados sobre una revisión inmutable.
- Versionar overlay de archivos sin guardar; descartar resultados que ya no corresponden a la versión del buffer.
- Evitar deadlocks al compartir un grafo mutable; no mantener un lock mientras se ejecuta layout costoso o llamadas externas.

## Diagramas

Pipeline: `consulta tipada → subgrafo/proyección → layout Rust → layout response → GPUI híbrido`. Layout independiente del backend de almacenamiento y de GPUI. GPUI mide contenido visual cuando corresponde; enviar métricas a motor para reflow. No recalcular durante cada pixel del arrastre.

## Refactorización

Diagrama envía intención tipada a Zed, no patch al motor. Zed/LSP calcula `WorkspaceEdit` o acción soportada; diff/previsualización, confirmación según riesgo, aplicar, reindexar, reconciliar selección con IDs lógicos, restaurar posiciones. Si no hay LSP o la operación es incierta: deshabilitar, no simular con reemplazos de texto.

## Seguridad y confianza

Motor accesible solamente desde sesión local autenticada (socket con permisos del usuario o endpoint local de acceso controlado). No escuchar en `0.0.0.0`. Limitar roots, tamaños, rutas y symlinks; limpiar stdout de protocolos; herramientas MCP solo lectura hasta decisión explícita. Ver `SECURITY.md`.
