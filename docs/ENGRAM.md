# Memoria del Proyecto con Engram

> **Regla del 2026-12-07: Engram se sincroniza, no se versiona.**
> `.engram/` vive en `.gitignore`. El store no viaja dentro de los commits.

El store local de cada persona sigue siendo su base SQLite (`~/.engram/engram.db`).
Lo que se sincroniza entre personas es la memoria, no un directorio dentro del repositorio.

> Requiere **Engram ≥ 3.7.2** (`engram --help` para verificar la versión).

---

## Por qué no se versiona

`.engram/` contiene **estado de runtime de una sesión de agente**: chunks binarios, un manifest
con quién y cuándo exportó, y la identidad del proyecto. No es fuente del producto.

Versionarlo tiene tres costos concretos:

| Costo | Qué pasa |
|---|---|
| Ruido en cada PR | Un chunk nuevo en cada sesión, en un archivo binario que nadie revisa en un diff |
| Contenido no revisado | Los chunks arrastran fragmentos de conversaciones y decisiones; quedan permanentes en la historia de Git |
| Orden de merge | Dos ramas que exportan a la vez producen un manifest que hay que resolver a mano, y eso termina decidiendo qué se mergea primero |

El conocimiento que **sí** importa ya tiene su lugar: una decisión va a `docs/rfc/` o a un ADR; un
hecho del proyecto va a un documento. Engram es el índice de trabajo, no el registro oficial.

---

## Qué se sincroniza

`.engram/` sigue existiendo en tu disco: `engram sync` escribe ahí. Simplemente Git lo ignora.

| Ruta | Contenido | ¿Se commitea? |
|------|-----------|---------------|
| `.engram/chunks/*.jsonl.gz` | Memorias exportadas de tu store local | **No** — ignorado por Git |
| `.engram/manifest.json` | Índice de chunks de tu máquina | **No** |
| `.engram/config.json` | Identidad del proyecto (`project_name`) | **No** |
| `~/.engram/engram.db` | Tu store local (SQLite + WAL) | **No**, nunca |

Los **prompts nunca se exportan** salvo pedido explícito con `engram sync --include-prompts`, y esa
decisión es individual.

---

## Regla del equipo

**Al empezar a trabajar** (cada sesión, después de `git pull`):

```bash
engram sync --import
```

**Antes de abrir un PR** (para que el conocimiento de los dos lados esté al día):

```bash
engram sync
```

Eso es todo. **No** se hace `git add .engram/`: el chunk no viaja en el PR, y `.gitignore` lo impide.

### Checklist antes de abrir un PR

- [ ] `git pull` sobre la base de la rama
- [ ] `engram sync --import` — traje lo que hicieron los demás
- [ ] `engram sync` — exporté lo mío a mi store
- [ ] `.engram/` **no** aparece en `git status` (está ignorado)
- [ ] La decisión que tomé quedó escrita en `docs/rfc/` o en un ADR, no sólo en memoria

---

## Cómo viaja la memoria entre personas

Al des-versionar, el transporte **por Git** deja de existir: no hay chunks en el repositorio que
importar. Quedan estas vías, en orden de preferencia:

| Vía | Cuándo usarla | Comando |
|---|---|---|
| Export/import puntual | compartir un tema concreto con otra persona | `engram export memoria.json --project architecture-ide` → `engram import memoria.json` |
| Cloud sync | si el equipo configura un servidor | `engram cloud enroll architecture-ide` + `engram sync --cloud` |
| Consulta directa | el otro necesita un dato concreto ahora | `engram search "<tema>"` en su propio store |

**Consecuencia honesta:** sin `.engram/` en Git y sin cloud configurado, el intercambio es manual.
Si el equipo decide que eso es demasiado, la conversación es "configuramos cloud sync", no "volvemos
a versionar el store".

---

## Privacidad

Los chunks de tu store local contienen sesiones y observaciones del trabajo real: rutas, nombres de
archivo, decisiones y fragmentos de código. Al no versionarse, no quedan en la historia de Git del
proyecto. Siguen existiendo en tu disco y en lo que exportes a mano: revisá qué compartís.

---

## Referencia de comandos

| Comando | Efecto |
|---------|--------|
| `engram sync` | Exporta memorias nuevas del proyecto a tu `.engram/` local |
| `engram sync --import` | Importa chunks presentes en tu `.engram/` local |
| `engram sync --status` | Estado de sincronización (no modifica nada) |
| `engram export <archivo>` | Exporta a JSON para compartir |
| `engram import <archivo>` | Importa un JSON exportado |
| `engram cloud enroll <proyecto>` | Habilita cloud sync para el proyecto |
| `engram stats --project architecture-ide` | Cuántas sesiones/observaciones hay localmente |

---

## Regla corta, para citar

> Antes de trabajar: `engram sync --import`. Antes de abrir PR: `engram sync`, sin commitear nada.
> El store es estado de runtime; lo que se revisa es el documento, no el chunk.
