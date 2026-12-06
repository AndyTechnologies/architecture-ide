# Diagramas, layouts, interacción GPUI

## Pipeline

`CodeGraph → proyección tipada → LayoutEngine en motor Rust → respuesta gRPC → render híbrido GPUI`.

**El motor calcula posiciones**, Zed dibuja. GPUI puede medir el contenido real de nodos; comunicar dimensiones y anchors al motor como entrada de layout. No incluir coordenadas de pantalla como propiedades de símbolos.

## Vistas V1

- Estructura: proyecto → paquetes → módulos/archivos.
- Diagrama UML de clases/traits/interfaces, atributos y métodos visibles según escala.
- Grafo de dependencias e imports entre módulos.
- Grafo de llamadas con evidencia, profundidad configurable y alertas sobre resolución parcial.

## Algoritmos

- **Árbol** para jerarquías/containment.
- **Sugiyama** para dependencias/call graph/UML de niveles.
- Force-directed y CFG layout en V2+; sujeto a benchmarks.
- Layout determinista cuando `snapshot + opciones + dimensiones` no cambian; usar IDs lógicos y orden canónico.

No adoptar paquete de layout externo hasta benchmark/licencia/aprobación. El starter trae un grid trivial *solo como demostración*, no la implementación de Sugiyama.

## Render híbrido GPUI

- Canvas para grid, aristas, rutas, halo, representaciones compactas.
- Componentes GPUI para nodos detallados visibles, inspector, tooltip, menús, interacciones accesibles.
- Nivel de detalle según zoom: módulo agregado → caja simple → clase/métodos.
- Consulta espacial, culling, presupuesto de nodos y aristas, throttling de layout.

## Gestos

- Click nodo = seleccionar y sincronizar con editor.
- Doble click = abrir definición.
- Pan/zoom, expandir/colapsar, enfocar vecinos, filtros por relación.
- Drag = mover localmente; al finalizar mandar `SaveLayout` por gRPC y recalcular rutas.
- Anclar nodo (`pinned`); auto-layout reubica solo nodos libres salvo solicitud de reset.
- Context menu `Rename` solo si proveedor semántico lo respalda; previsualizar diff.

## Persistencia visual

Clave `(workspace lógico, vista, layout profile, node stable id)`. Guardar posición, fijación, zoom/cámara opcional, grupos abiertos y configuración de layout; no mezclar con CodeGraph sin una decisión sobre D20.

## Escalabilidad

Medir 100, 1.000, 10.000 y 50.000 nodos generados; no pintar el grafo completo si el usuario ve 20. Paginación/expansión, grouping, culling y cache de posiciones. No prometer 60 FPS sin pruebas GPUI reales.

## Sincronización

Cada frame corresponde a un snapshot o overlay. No enlazar aristas de revisiones diferentes. Solicitar resync si llegan deltas incompletos. El evento de selección incluye su origin (`editor` o `graph`) para evitar loops de eventos.
