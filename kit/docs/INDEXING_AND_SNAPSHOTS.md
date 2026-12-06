# Indexación, versiones y snapshots

## Flujo inicial

- Scan completo determinista con archivos admitidos (respetando manifests, ignores, exclusiones por seguridad y tamaño).
- Parseo mediante CodeGraph y relaciones semánticas disponibles.
- Normalizar a un modelo lógico con fuentes y diagnósticos.
- Validar candidate snapshot con conjuntos ordenados y versiones exactas.
- Publicación atómica del snapshot a las consultas; opcional persistencia según D20.

## Incremental

1. Evento de fichero guardado o buffer editado → `(workspace, path, sourceVersion)`.
2. Descartar eventos antiguos y coalescer ráfagas; debouncing únicamente para eficiencia.
3. Invalidar nodo(s) del archivo y dependencias inversas relevantes.
4. Recalcular únicamente el área afectada; preservar los lectores sobre snapshot anterior.
5. Validar claves, aristas y dependencias re-evaluadas.
6. Publicar nueva revisión; emitir delta gRPC. Si falta una secuencia, cliente solicita resync.

La caché de CodeGraph puede acelerar; no es la fuente de corrección. Al cerrar/reabrir un workspace, recomprobar versiones de origen.

## Buffers sin guardar

Zed envía overlay versionado. Es estado de sesión, nunca persistir como si fuera archivo de disco. Un `GetProjection` debería poder solicitar la vista confirmada o la vista overlay del buffer; siempre indicar qué versión se está mostrando.

## Consistencia y errores

Si hay parse error local, conservar la última versión coherente con diagnóstico visible; no reemplazar silenciosamente con un grafo vacío. Una relación no resuelta se representa como diagnóstico; no inventar destino. Si cambia una fuente mientras el indexado corre, descartar resultado y reintentar si es necesario.

## Hashes y snapshots

- FNV-1a existente de CodeGraph: útil para change detection rápido, no es identidad fuerte de un snapshot público.
- Hash fuerte para snapshots publicados: preferiblemente BLAKE3 después de decisión de dependencias; incluir versión de analizador, esquema, configuración relevante y orden canónico de archivos/relaciones.
- ID de revisión local (`u64`) es monotónico por sesión; `snapshot_id` estable/validable es distinto.

## Pruebas obligatorias

- Borrado, rename, mover un símbolo, mover archivo, múltiples workspaces.
- Comparar índice incremental vs full rebuild (mismas relaciones resolubles).
- Overlay versión X que termina después de overlay X+1 no gana.
- Nodo fijado conserva posición si identidad permanece, no si cambia de entidad sin evidencia.
- Código inválido temporal no hace desaparecer relaciones confirmadas sin una señal de estado stale.
