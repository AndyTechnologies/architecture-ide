# Fuentes, licencias y procedencia

## Repositorios externos que NO se incluyen en este ZIP

- **Zed**: https://github.com/zed-industries/zed — repositorio con materiales bajo diferentes avisos (incluye `LICENSE-APACHE` y `LICENSE-GPL`). Revisar licencia aplicable a cada crate y producto antes de distribuir. No asumir una licencia uniforme.
- **CodeGraph nativo Rust**: https://github.com/codegraph-ai/CodeGraph — principal `LICENSE` Apache-2.0 y `NOTICE`; comprobar dependencias y módulos Pro antes de redistribuir.
- **Gentle Shell**: https://github.com/Gentleman-Programming/gentle-shell — runtime externo del usuario, no copiado.
- **Gentle Shell GPUI**: https://github.com/Gentleman-Programming/gentle-shell-gpui — implementación de referencia para Rust/GPUI + RPC; no copiada.
- **Pragmatic Engineering**: https://github.com/pazos-dev/pragmatic-engineering — reglas propias del usuario. Aquí se incluye una skill adaptada al proyecto; no una copia sincronizada del repositorio.
- **Prototipo anterior**: https://github.com/AndyTechnologies/architecture-ide — fuente conceptual histórica, no copiado.

## Versiones

Documentación basada en revisión pública hecha el 2026-12-06; CodeGraph Cargo workspace declaraba `0.21.2` en la inspección. No queda fijado commit en este ZIP. `bootstrap.sh` escribe el commit descargado en `upstreams/SOURCE_REVISIONS.txt` cuando se ejecuta.

## Licencia del contenido nuevo

Este kit fue generado específicamente para planificar el proyecto. No incluye archivos completos de terceros ni determina la licencia de su futura combinación distribuida. Antes de publicarlo como paquete de software, elegir una licencia para el código propio y completar revisión jurídica de las licencias de Zed y dependencias.
