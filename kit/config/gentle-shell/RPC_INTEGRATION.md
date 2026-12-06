# Integración Gentle Shell por RPC

Arquitectura aprobada: ejecutar el runtime del usuario desde su instalación en modo `gentle-shell --mode rpc`, comunicarse vía JSONL/stdin/stdout y representar la sesión en GPUI. El proyecto de referencia es `Gentleman-Programming/gentle-shell-gpui`, especialmente `crates/pi-rpc/`.

**Advertencia:** no todos los eventos y comandos se documentan en este ZIP. Leer `crates/pi-rpc` y las pruebas de la versión fijada. No suponer los schemas de eventos ni escribir un cliente 'optimista' basado en mensajes inventados.

Capacidades a demostrar:

- Descubrimiento del ejecutable y salud del runtime.
- Inicio/cierre de sesión por workspace y cancelación.
- Envío de instrucciones y recepción de respuestas, herramientas y subagentes.
- Estados de consentimiento/permiso efectivos del agente.
- Preservación de perfiles de agente, selección de modelo, Engram, skills y autenticación existentes.
- Visualización de diff y errores de sesión.
- Uso de MCP arquitectónico con scopes por workspace; no inyección obligatoria de contexto redundante.

No exportar secretos ni perfiles al repositorio del IDE. ACP de Zed permanece disponible de forma independiente.
