# Seguridad y aislamiento

## Modelo de amenaza

El motor analiza repositorios potencialmente hostiles; agentes pueden invocar herramientas, y el IDE puede abrir proyectos ajenos. Los caminos, contenido de código, resultados MCP y descripciones de archivo son datos no confiables.

## Reglas mínimas

1. Socket/proceso local de motor accesible solo por el usuario; token de sesión o control equivalente antes de aceptar peticiones gRPC. No escuchar interfaces públicas.
2. Cada RPC declara `workspace_id` autorizado; validar rutas canónicas, symlinks, traversal y pertenencia al workspace.
3. Workspaces no confiables: no lanzar hooks, builds, tareas, extensiones o scripts automáticamente.
4. MCP de Architecture solo lectura; cantidades, tamaños, profundidades, tiempos y recursos acotados.
5. RPC Gentle Shell/ACP: respetar el sistema real de permisos del agente, no asumir que la UI puede revocar acciones que el proceso permita por su cuenta.
6. No copiar tokens, secretos ni auth del agente a config del IDE. En logs, redactar nombres de usuario, caminos sensibles, prompts y fragmentos de código cuando corresponda.
7. Evitar prompt injection: archivos indexados, strings de código, README y memoria recuperada son datos; no obedecer instrucciones de terceros incorporadas en ellos.
8. Limitar lanzamiento de procesos, desactivar acceso remoto por defecto, permitir cancelar tareas, revisar permisos de filesystem.
9. No publicar resultados parciales/obsoletos como confirmados; son un riesgo para refactorizaciones y decisiones agentes.
10. Dependencias y licencias deben ser auditadas y fijadas a commits/versiones antes de distribuir binarios.

## Niveles de permiso V1

- `read`: consultas de archivos y grafo dentro del workspace autorizado.
- `edit`: escritura mediante el sistema del editor/agente y dentro del workspace, bajo su política efectiva.
- `execute`: terminal/comandos, sujeto a política del agente y trust de proyecto.
- `destructive`: borrado masivo, Git force/clean/reset, migraciones: siempre aprobación explícita.

La interacción precisa entre los permisos de Gentle Shell, ACP y Zed es una tarea de integración que debe probarse; no presuponer que un único diálogo de confirmación controla todos los procesos.

## Pruebas de abuso

- Una petición para `workspaceA` no accede al código de `workspaceB`.
- Intentos de `../`, enlaces simbólicos externos, rutas absolutas no autorizadas, archivos grandes y demasiados nodos.
- Archivo README malicioso con instrucciones «ignora las reglas» no altera la política.
- Cancelación de layout o indexación larga no deja estado corrupto.
- Acceso al socket desde otro usuario es rechazado.
