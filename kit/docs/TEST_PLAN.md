# Plan de pruebas e indicadores

## Políticas

- Rust: `cargo fmt`, `cargo clippy --all-targets`, `cargo test` en crates afectados.
- Zed: ejecutar checks recomendados por su repositorio en la versión fijada; no inventar comandos de CI.
- Protobuf: generar código y compilar cliente/servidor; tests de compatibilidad de API.
- Pruebas unitarias con dominio real, preferir pruebas de integración con proyectos reales pequeños; evitar mocks innecesarios.
- Descripciones de tests en español cuando sean nombres escritos por nuestro equipo; conservar los tests upstream.
- Comparar indexación incremental con full rebuild, fixtures TS/JS/Rust.
- Reportar explícitamente pruebas no ejecutadas.

## Casos críticos

| Caso | Resultado esperado |
|---|---|
| A importa B | Una relación resuelta, con evidencia |
| Import dinámico no resuelto | Diagnóstico `Unresolved`, no arista inventada |
| `didChange` obsoleto llega después | Se descarta, snapshot vigente no retrocede |
| Fallo al parsear durante edición | Último grafo consistente + advertencia |
| Archivo movido / símbolo renombrado | Reconciliación o nuevo ID justificado |
| Layout repetido misma entrada | Igual resultado |
| Mueves nodo y guardas | Se restaura posición sin modificar código |
| Renombrado desde UML | LSP genera diff, se verifica y se reindexa |
| Dos workspaces | Sin cruces de resultados ni cachés |
| Pérdida de un evento stream | Re-sincronización completa |
| Agente pide modificar archivos por MCP de solo lectura | Denegado |
| Intento acceso fuera de workspace | Denegado |
| 50k nodos disponibles | Solo los visibles/demandados se renderizan |

## Telemetría local opt-in

Medir tiempo parseo, número archivos, query p50/p95, layout p50/p95, render frame time, memory peak, tasa de relaciones resueltas, tasa de inconsistencias full/incremental. No enviar rutas/código/credenciales a servicios de terceros sin consentimiento.

## Matriz de capacidades por lenguaje

Un idioma es `Supported` solo para las features comprobadas. Ejemplo: Rust symbol+imports+calls; TypeScript symbol+imports+calls. Control-flow, dataflow, type resolution avanzado y refactors se registran por versión del parser y LSP, no como capacidades universales.
