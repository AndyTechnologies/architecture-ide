# Memoria del Proyecto con Engram

Las memorias de Engram de este proyecto se versionan dentro del repositorio, en `.engram/`,
para que todo el equipo trabaje sobre el mismo store de conocimiento.

El store local de cada persona sigue siendo su base SQLite (`~/.engram/engram.db`).
Lo que viaja por Git son **chunks exportados**: archivos append-only que se importan al store local.

> Requiere **Engram ≥ 3.7.2** (`engram --help` para verificar la versión).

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
