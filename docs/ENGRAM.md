# Memoria del Proyecto con Engram

Las memorias de Engram de este proyecto se versionan dentro del repositorio, en `.engram/`,
para que todo el equipo trabaje sobre el mismo store de conocimiento.

El store local de cada persona sigue siendo su base SQLite (`~/.engram/engram.db`).
Lo que viaja por Git son **chunks exportados**: archivos append-only que se importan al store local.

> Requiere **Engram ≥ 3.7.2** (`engram --help` para verificar la versión).

---

## Regla del equipo: sincronizar siempre

Trabajar en conjunto con Engram **obliga a sincronizar**. La memoria que no viaja al repo no
existe para el resto del equipo: quien no sincroniza deja a los demás razonando sobre un estado
viejo del proyecto, y sus propias conclusiones se pierden para el que venga después.

**Al empezar a trabajar** (cada sesión, después de `git pull`):

```bash
engram sync --import
```

**Al terminar** (siempre, sin excepción, aunque parezca poco lo que se hizo):

```bash
engram sync
git add .engram/ && git commit -m "sync engram memories"
```

Si se trabaja en una rama, el chunk viaja con la rama: antes de pedir review, el `.engram/` de la
rama tiene que estar actualizado. Un PR sin sync es un PR que deja al revisor sin el contexto con
el que se tomó la decisión.

### Qué pasa si no sincronizás

| Situación | Consecuencia |
|-----------|--------------|
| No se hace `--import` al empezar | Se trabaja sobre memoria vieja y se duplican o contradicen decisiones ya tomadas |
| No se hace `sync` al terminar | Lo aprendido queda sólo en la máquina de uno; el otro no lo tiene y el trabajo se repite |
| Se hace `sync` pero no se commitea | Idéntico al anterior: si no está en Git, no existe para el equipo |
| Se mergea un PR sin el chunk | El contexto de esa decisión entra tarde, en un commit suelto y desconectado del cambio |

### Checklist antes de abrir un PR

- [ ] `git pull` sobre la base de la rama
- [ ] `engram sync --import` — traje lo que hicieron los demás
- [ ] `engram sync` — exporté lo mío
- [ ] `.engram/` incluido en el commit
- [ ] `engram sync --status` sin chunks pendientes de importar

---

## Qué se versiona

| Ruta | Contenido | ¿Se commitea? |
|------|-----------|---------------|
| `.engram/config.json` | Identidad del proyecto (`project_name: architecture-ide`) | Sí |
| `.engram/manifest.json` | Índice de chunks exportados (quién, cuándo, cuántas memorias) | Sí |
| `.engram/chunks/*.jsonl.gz` | Memorias exportadas (sesiones, observaciones) | Sí |
| `~/.engram/engram.db` | Store local de cada máquina (SQLite + WAL) | **No**, nunca |

Los **prompts no se exportan por defecto**. Para incluirlos hay que pedirlo explícitamente
con `engram sync --include-prompts`; esa decisión es individual y consciente.

---

## Primera vez (después de clonar)

```bash
engram sync --import   # trae al store local todas las memorias del repo
engram sync --status   # verifica: chunks locales / remotos / pendientes de importar
```

`engram init architecture-ide` sólo es necesario si `.engram/config.json` no existe
(ya está commiteado, así que normalmente no hace falta).

A partir de ese momento las herramientas de memoria del agente (`mem_search`, `mem_save`, …)
funcionan con normalidad: el proyecto detectado es `architecture-ide`, el mismo que el del repo.

---

## Ciclo de trabajo

Cada persona, en su máquina:

1. Trabaja; el agente guarda observaciones en el store local.
2. Exporta los cambios a un chunk nuevo:

   ```bash
   engram sync
   ```

   El comando indica qué chunk creó, o `Nothing new to sync` si no hubo cambios.

3. Commitea `.engram/` junto con su trabajo (o en un commit propio):

   ```bash
   git add .engram/ && git commit -m "sync engram memories"
   ```

4. La otra persona trae los cambios:

   ```bash
   git pull
   engram sync --import
   ```

### Por qué no genera conflictos

Cada `engram sync` escribe **un chunk nuevo en un archivo con nombre único**
(`.engram/chunks/<id>.jsonl.gz`); los chunks ya existentes nunca se reescriben.
Dos personas pueden sincronizar en paralelo sin pisarse.

La única superficie compartida es `.engram/manifest.json`. Si dos ramas lo modifican a la vez,
Git marca conflicto: la resolución correcta es **conservar las entradas de ambos lados**
(es una lista; no se elige una) y luego correr `engram sync --status`.

### Reglas

- No editar a mano `chunks/` ni `manifest.json`.
- No borrar chunks: son el registro histórico compartido.
- `engram sync --all` exporta todos los proyectos del store local, no sólo éste.

---

## Privacidad

Los chunks contienen sesiones y observaciones del trabajo real: pueden incluir rutas,
nombres de archivos, decisiones y fragmentos de código. Una vez commiteados quedan
en la historia de Git de forma permanente; excluirlos después no los borra del historial.

Por eso los prompts están excluidos por defecto y no conviene agregarlos salvo que
todo el equipo lo decida explícitamente.

---

## Referencia de comandos

| Comando | Efecto |
|---------|--------|
| `engram sync` | Exporta memorias nuevas del proyecto a `.engram/chunks/` |
| `engram sync --import` | Importa al store local los chunks presentes en `.engram/` |
| `engram sync --status` | Estado de sincronización (no modifica nada) |
| `engram sync --include-prompts` | Exporta también los prompts (decisión explícita) |
| `engram sync --all` | Exporta todos los proyectos del store |
| `engram init <nombre>` | Crea `.engram/config.json` (sólo si falta) |
| `engram stats --project architecture-ide` | Cuántas sesiones/observaciones hay localmente |

---

## Regla corta, para citar

> Antes de trabajar: `engram sync --import`. Antes de cerrar: `engram sync` + commit de `.engram/`.
> No es opcional: la memoria compartida es parte del trabajo, no un extra.
