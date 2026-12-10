---
name: Tarea
about: Declarar un tema antes de planificarlo o empezar a trabajarlo
title: ''
labels: proposed
assignees: ''
---

<!-- Una tarea = un tema. Si el tema ya tiene issue, comentá ahí en vez de abrir otro. -->

## Base

<!-- `git fetch origin && git rev-parse --short origin/main`. Va el hash de `main` contra el que se
     planificó, o «ninguno todavía»; nunca el nombre de una rama. Se pregunta porque sin la base no
     se distingue «esto está mal» de «esto se escribió sobre un árbol viejo». -->

## RFC/ADR que lo gobierna

<!-- El documento que decide esto, por ruta (`docs/rfc/…`, `docs/bible/decisions/…`). «Ninguno, y por
     qué» es una respuesta válida: muchos issues no tienen documento que los gobierne, y un campo que
     castiga la honestidad se llena con una referencia que parece plausible. -->

## Objetivo

<!-- Qué queda resuelto cuando esto termina. Una frase. -->

## Alcance

<!-- Archivos, crates o documentos que toca. -->

## Fuera de alcance

<!-- Lo que explícitamente NO entra, para no discutirlo después. -->

## Criterio de terminado

<!-- Cómo se sabe que está hecho. Verificable: un test, un comando, un documento. -->

## Cómo se verifica

```bash
# el comando que lo prueba
```

## Al empezar

- [ ] Asignado a quien lo trabaja
- [ ] Etiqueta `in-progress`
- [ ] Comentario con rama, plan en 2–3 pasos, y si toca algo compartido
      (`proto/`, `architecture-domain`, `architecture-ir`, contratos)
- [ ] Antes de escribir, base reconfirmada contra `origin/main`, y el documento que gobierna el tema
      sigue vigente ahí
