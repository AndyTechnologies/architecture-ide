# Agentes, Gentle Shell, ACP y MCP

## Decisiones

- Programación supervisada en V1 (D15).
- Integración directa `gentle-shell --mode rpc` en el fork Zed (D16) reutilizando la arquitectura y el transporte del proyecto `gentle-shell-gpui` como referencia, **sin copiarlo entero automáticamente**.
- Agentes alternativos vía ACP.
- Herramientas de grafo por MCP de solo lectura, sobre consultas compartidas con GPUI.
- Contexto progresivo D17: señales editor/diagrama + grafo, sin duplicar CodeGraph/Engram ni introducir contenido innecesario por defecto.

## Límites de producto

Gentle Shell es el propietario de agentes, perfiles, modelos, subagentes, sus cambios, memoria Engram y permisos propios. Architecture IDE solo administra la presentación GPUI, vinculación a workspaces, contexto y mecanismos de revisión de edición desde el editor.

CodeGraph del nuevo fork puede incluir memoria/embeddings; no desplegar una segunda memoria por defecto. Identificar funciones presentes y desactivar las que resulten redundantes sin romper la API upstream.

## Herramientas MCP candidatas

`find_symbol`, `get_symbol`, `get_dependencies`, `find_references`, `get_subgraph`, `analyze_impact`, `get_call_graph` (cuando se resuelva), `get_diagram_projection`. Cada herramienta responde con `workspace`, `snapshot`, `limit`, `source`, `status` y advertencias de incompletitud. Antes de crear nombres duplicados, evaluar los nombres de herramientas `codegraph_*` existentes y preferir un alias compatible.

## Contexto progresivo

1. El editor sugiere workspace, selección y archivo activo como *señales*, no como instrucciones del usuario.
2. Gentle Shell ya usa sus herramientas para recuperar información; el IDE puede ofrecer un paquete inicial breve si existe coincidencia clara y el usuario lo permite.
3. El agente profundiza mediante herramientas MCP limitadas (depth, count, token budget, timeout).
4. Toda respuesta incluye fuente y revisión; no inventar precisión cuando un lenguaje o analizador carece de capacidades.
5. Engram recuerda decisiones; no usarlo como verdad del código actual sin contrastar contra el snapshot.

## Integración RPC

Referencia oficial: https://github.com/Gentleman-Programming/gentle-shell-gpui (crate `pi-rpc`). Ejecutar Gentle Shell desde su instalación, heredando solo variables autorizadas; no modificar ni clonar su configuración. Versionar adaptador de eventos, sesiones y permisos tras inspeccionar el protocolo real. **No inventar mensajes JSON de RPC**.

## ACP

Mantener el soporte ACP de Zed para otros agentes. La interfaz gráfica debería poder seleccionar proveedor; no asumir que los permisos ACP de Zed se aplican automáticamente a herramientas internas de un agente externo.

## Revisión de cambios

- Herramientas MCP arquitectónicas: solo lectura.
- Edición y comandos se controlan en el agente/editor donde efectivamente se ejecutan.
- Cambios multiarchivo o sensibles: vista previa de diff, confirmación, tests y comparación de impacto antes/después.
- No emitir herramientas que escriban directamente en CodeGraph como mecanismo de edición de código.

## Trabajo recomendado por agente

Ver `agents/roles/` y `agents/prompts/`. Un agente coordinador decide tareas; otros especialistas son opcionales solo si hay unidad de trabajo independiente. No levantar múltiples subagentes por costumbre.
