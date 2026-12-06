# Project Bible — Architecture IDE v2 (diseño consolidado)

## Identidad del producto

Architecture IDE es un **IDE completo**, fork de Zed, con edición de código, terminal, Git, depuración, extensiones, agentes, y como diferenciador principal vistas arquitectónicas interactivas y sincronizadas con el código. No es un visor aislado ni una aplicación web Tauri.

**Objetivo:** permitir que desarrolladores y agentes comprendan estructura, relaciones y evolución de un sistema; naveguen entre código y diagramas; refactoricen con seguridad; y, en versiones posteriores, exploren control y flujo de datos con evidencia y límites explícitos.

## Principios invariantes

1. **Un solo código fuente de verdad:** los diagramas derivan del código y sus manifiestos; sus posiciones manuales son estado visual separado.
2. **Evidencia antes que inferencia:** cada relación y símbolo debe referenciar archivo/versión/rango/proveedor, o presentarse como ambiguo/no resuelto.
3. **Ninguna edición ciega:** el grafo no reescribe código. La edición va por Zed, LSP o herramientas autorizadas del agente; diff y tests según riesgo.
4. **Motor separable:** fork CodeGraph ejecutado como proceso Rust independiente, conectado a Zed con gRPC + Protobuf.
5. **Multirraíz:** un proceso por instancia de IDE, que atiende múltiples workspaces y mantiene sesiones aisladas.
6. **Canon lógico estable:** el API público usa identidades, tipos y snapshots estables, no IDs numéricos de CodeGraph ni nodos de GPUI.
7. **Reutilización pragmática:** no reimplementar parser, LSP, terminal, debugger, agent runtime o memoria que ya exista y sirva.
8. **Seguridad por defecto:** workspace trust, autenticación local, paths restringidos, presupuestos y cancelación; agentes supervisados.
9. **Incremental verificable:** comparación contra reindexación completa y publicación atómica de snapshots coherentes.
10. **Primero un flujo vertical:** archivo real → índice → grafo → proyección → layout → GPUI → navegación.

## Tres piezas principales

**Architecture IDE (fork Zed):** interfaz nativa GPUI, editores, selección y navegación, refactorización mediante LSP, interacciones del diagrama, sesión de agente y control de permisos; conexión a motor gRPC.

**Architecture Engine (fork codegraph-ai/CodeGraph):** parsers, indexador, almacenamiento, grafo, consultas, extensiones de identidades/snapshots, proyecciones, layout y API gRPC. MCP/LSP existentes pueden coexistir bajo contratos claros.

**Gentle Shell (runtime externo):** sus propias configuraciones de agentes, subagentes, modelos, memoria Engram y skills. Integración nativa mediante RPC/JSONL inspirada en gentle-shell-gpui; ACP permanece para otros agentes; MCP da acceso a herramientas del grafo. No duplicar su memoria.

## Niveles de análisis

- **Nivel 1, V1:** workspace, proyecto, paquete y dependencias externas.
- **Nivel 2, V1:** directorios, archivos, módulos, importaciones.
- **Nivel 3, V1:** clases/structs/interfaces/traits, funciones, métodos, relaciones conocidas (declara, usa, importa, extiende, implementa, llama).
- **Nivel 4, V2+:** CFG por función, rutas de ejecución, flujo de datos, impacto avanzado, métricas y posibles estimaciones de Big-O fundamentadas. Una llamada estática no garantiza ejecución en runtime.

La sintaxis Tree-sitter es fuente de evidencia; no sustituye al dominio de grafos. Los LSP enriquecen la resolución cuando sea posible, sin inventar enlaces.

## Diagramas V1

- Vista de arquitectura de proyectos/paquetes.
- Dependencias entre módulos y archivos.
- UML de clases y jerarquías.
- Grafo de llamadas de funciones donde exista resolución suficiente.
- Exploración bidireccional con código, zoom, pan, selección, agrupación, minimapa posterior, layouts personalizados y fijación de posiciones.
- Refactorización visual inicial: acciones que Zed/LSP realmente soportan, p. ej. renombrado con vista previa y control de versiones.

Layouts calculados en Architecture Engine; GPUI usa render híbrido. El motor devuelve posiciones/rutas, la UI anima arrastres localmente y confirma cambios por gRPC al terminar el gesto.

## Agentes V1

- Programación supervisada, no autonomía ilimitada.
- Gentle Shell por RPC + reutilización de sus perfiles y memoria; otros agentes por ACP.
- MCP de arquitectura de solo lectura. Edición solo por herramientas ya autorizadas del entorno agente/editor.
- Contexto progresivo: contexto inicial pequeño cuando aporte valor; consultas posteriores por MCP; respetar los mecanismos existentes de CodeGraph, Gentle y Engram.
- Skills del proyecto se leen antes de operar; inspeccionar y reutilizar código antes de generar nuevos módulos.

## Exclusiones explícitas

- No reemplazar Zed por un nuevo editor, ni duplicar depuración/terminal/Git.
- No fabricar Big-O universal ni afirmar CFG/dataflow precisos para todos los lenguajes.
- No copiar CodeGraph Pro ni confundir funciones comunitarias con comerciales.
- No modificar el grafo canónico para reflejar posiciones visuales.
- No elevar resultados obsoletos o parciales a estado confirmado.
- No incluir tokens, contraseñas ni perfiles privados en configuración versionada.

## Entregable inicial verificable

En el fork Zed: abrir un workspace, seleccionar una clase TS/Rust, solicitar al motor gRPC una proyección de clases real, recibir layout, pintar nodos y conexiones en GPUI, hacer clic en el nodo y saltar al código. Al renombrar un método, actualizar el índice y el diagrama sin perder posiciones de los nodos que conservan identidad lógica.
