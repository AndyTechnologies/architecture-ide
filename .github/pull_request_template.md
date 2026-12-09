## Issue

Closes #

<!-- Si no hay issue, explicá acá por qué: ¿es trabajo no declarado? ¿Surgió de otro issue? -->

## Qué cambia

<!-- Dos o tres líneas. Qué queda distinto cuando esto mergea. -->

## Cómo se verifica

```bash
# el comando que lo prueba
```

## Checklist

- [ ] El issue existe y está declarado (si es trabajo surgido de imprevisto, lo digo arriba)
- [ ] `git pull` sobre la base y `engram sync --import` antes de empezar
- [ ] `engram sync` antes de abrir esta PR (el store no se versiona)
- [ ] Leí los RFC y ADR vigentes que tocan este tema
- [ ] Agregué o actualicé el test que cubre el comportamiento
- [ ] Actualicé la documentación que describe lo que cambié
- [ ] Si agregué o modifiqué documentación, corrí `python3 scripts/check-docs.py` y pegué arriba su comando, su exit code y su salida entera (`docs/WAY-OF-WORKING.md` §8)
- [ ] El PR entra en ~400 líneas; si no, está partido o lo justifico abajo
