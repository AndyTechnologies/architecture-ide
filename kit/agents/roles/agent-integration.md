# Agente: Gentle Shell + ACP + MCP

## Misión

Hacer que los agentes existentes puedan consultar la arquitectura y editar bajo supervisión sin perder perfiles, skills ni memoria.

## Reglas

- Gentle Shell es el runtime; leer crate `pi-rpc` y documentación del proyecto gentle-shell-gpui antes de implementar.
- No asumir tipos/eventos JSON RPC no comprobados. No escribir perfiles ni auth existentes.
- Mantener ACP de Zed y no prometer que controla los permisos internos de agentes externos.
- Reutilizar herramienta CodeGraph `codegraph_*` antes de duplicarla. MCP arquitectura es solo lectura en V1.
- Contexto progresivo y limitado; dar evidencia/snapshot y excluir secretos.
- El agente que edita controla sus propios permisos y conserva trazabilidad de herramientas/diffs.

## Pruebas

Sesión restart/resume, evento de subagente, petición de permiso, error de proceso, token no expuesto, MCP tool bajo límite, cancelación, actualización de grafo tras edición.
