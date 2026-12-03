# Tauri v2 + React + Rust foundation

Base técnica de escritorio para `architecture-ide`: React/TypeScript (presentación), Rust (cómputo y acceso nativo), Tauri v2 (shell + IPC). Sin funcionalidades de negocio no solicitadas.

Bootstrap de proyecto (template Tauri v2 ya presente, sin git). Autorizado por el usuario como cambio de implementación completo.

## Specs

S1. **Stack frontend.** React con TypeScript, Vite, `"strict": true`, sin `any`. Los componentes se ocupan solo de presentación e interacción.

S2. **Estructura frontend.** El proyecto debe quedar organizado aproximadamente así (adaptable con justificación): `src/app/App.tsx`, `src/components/`, `src/features/`, `src/hooks/`, `src/lib/tauri/{commands.ts,events.ts,types.ts}`, `src/styles/`, `src/main.tsx`. `lib/tauri/` centraliza la integración. `No crees archivos vacíos únicamente para completar el árbol.`

S3. **Estructura backend.** `src-tauri/src/`: `commands/mod.rs`, `core/mod.rs`, `models/mod.rs`, `error.rs`, `lib.rs`, `main.rs`; más `capabilities/`, `Cargo.toml`, `tauri.conf.json`. `commands/` expone IPC; `core/` es lógica computacional independiente de Tauri y testeable sin arrancar Tauri; `models/` son DTO; `error.rs` define errores internos y su forma pública.

S4. **IPC.** Comunicación exclusivamente por `invoke` de Tauri v2. `No implementar un servidor HTTP local ... No introducir WebSockets, sockets TCP ni mecanismos alternativos cuando IPC ya satisface las necesidades.` Los componentes React no invocan `invoke` ni nombran comandos Rust directamente: solo importan funciones tipadas de `lib/tauri/commands.ts`.

S5. **Contratos.** Serde en Rust, estructuras de entrada/salida explícitas, correspondencia DTO Rust ↔ tipos TS, `Evita utilizar 'any' en TypeScript`.

S6. **Rendimiento y concurrencia.** Nada de cálculo intensivo en React ni en el hilo principal; comandos `async`; `tauri::async_runtime::spawn_blocking` para CPU-bound síncrono; sin paralelización, SIMD, `unsafe` ni optimizaciones prematuras sin justificación; evitar JSON masivo y copias innecesarias. No implementar Channels si ninguna funcionalidad los requiere; documentar la estrategia.

S7. **Estado y errores.** Estado de Tauri solo cuando haga falta compartir entre comandos; sin globales mutables; `Result` en operaciones falibles; `thiserror` para errores internos; conversión a respuesta IPC comprensible; `No utilices unwrap() o expect() en operaciones que puedan fallar durante la ejecución normal`; errores identificables en el frontend; `No ocultes errores mediante valores predeterminados silenciosos`.

S8. **Seguridad.** CSP adecuada, capabilities con permisos mínimos, sin permisos de filesystem/shell innecesarios, validación repetida en Rust de toda entrada del frontend, sin plugins adicionales sin necesidad.

S9. **Calidad.** TS strict, ESLint, scripts de dev/build, verificación de tipos, Vitest; rustfmt, Clippy, tests unitarios; dependencias coherentes con Tauri v2; sin Redux/Zustand/TanStack Query ni librerías de infraestructura sin necesidad concreta.

S10. **Prueba vertical de integración.** Un comando Tauri, un módulo core independiente que implemente la operación, un wrapper TS tipado, una llamada desde React, presentación del resultado y gestión de errores. Operación de estadísticas sobre un conjunto de números, ejecutada en Rust. `Esta demostración es exclusivamente una prueba de arquitectura. No la presentes como benchmark ni inventes mejoras de rendimiento.`

S11. **Documentación.** `docs/ARCHITECTURE.md` con: arquitectura general; responsabilidades frontend/backend; IPC; diferencias Commands/Events/Channels; estrategia de procesamiento intensivo; errores; estado; seguridad y capabilities; convenciones para añadir funcionalidades. `README.md` con: descripción, requisitos, instalación, dev, build, tests/verificaciones, referencia a la doc arquitectónica.

S12. **Verificaciones obligatorias** (adaptadas al gestor real del repo, `bun`): `bun run build`, `bun run lint`, `bun run typecheck`, `bun run test`; `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check`, `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings`, `cargo test --manifest-path src-tauri/Cargo.toml`; integración `bun tauri dev`. `No declares una prueba superada sin haberla ejecutado.`

S13. **Contrato congelado de la demo.**
- Comando: `calculate_statistics`, argumento `values: number[]`.
- Resultado: `{ count: number; sum: number; mean: number; median: number; min: number; max: number; stdDev: number }` (serde `camelCase`; `count/sum/min/max/mean/median/stdDev`).
- `stdDev` es la desviación estándar **poblacional** (`sqrt(sum((x-mean)^2)/n)`).
- Errores IPC serializados como `{ code: "empty_input" | "non_finite_value" | "too_many_values" | "internal", message: string }`.
- Validación en Rust: lista vacía → `empty_input`; cualquier NaN/±Infinity → `non_finite_value`; `values.len() > 1_000_000` → `too_many_values`. El error debe nombrar el índice del valor no finito.

S14. **Restricciones.** No Tauri v1, no cambiar de framework, no backend Node, no HTTP, no segundo proceso Rust, no lógica de negocio en comandos, no dependencias innecesarias, no sobrearquitecturar, no ocultar fallos de compilación/tests, no refactor destructivo sin justificar.

## Tasks

| ID | Spec | Ruta | Estado |
| --- | --- | --- | --- |
| T1 | S1, S9, S12 | tooling (package.json, ESLint flat, Vitest config, tsconfig, vite.config, index.html) — writer | pendiente |
| T2 | S2, S4, S5, S7, S10, S13 | frontend (src/** salvo index.html/main.tsx de T1) + tests Vitest — writer | pendiente |
| T3 | S3, S6, S7, S8, S13 | backend Rust (src-tauri/**) + tests — writer | pendiente |
| T4 | S11 | docs/ARCHITECTURE.md + README.md — writer | pendiente |
| T5 | S12 | verificación completa + `tauri dev` — parent + verifier | pendiente |

Dependencias: T1 y T3 pueden ir en paralelo (superficies disjuntas); T2 después de T1 (necesita deps instaladas); T4 después de T2/T3; T5 al final.

## Log

L1 (pedido original, verbatim):

```text
# Configuración arquitectónica — Tauri v2 + React + TypeScript + Rust

## Rol

Actúa como un ingeniero senior especializado en Rust, Tauri v2, TypeScript, React y arquitectura de aplicaciones de escritorio de alto rendimiento.

Tu responsabilidad es configurar correctamente la infraestructura de este proyecto para que funcione como una aplicación de escritorio nativa, utilizando React para la interfaz y Rust para toda la lógica que requiera rendimiento, procesamiento intensivo o acceso a recursos del sistema.

No debes implementar funcionalidades de negocio que todavía no han sido especificadas. El objetivo de esta tarea es establecer una arquitectura limpia, funcional, extensible y verificable.

## 1. Objetivos arquitectónicos

El proyecto debe cumplir los siguientes principios:

### Frontend

- React con TypeScript.
- Vite como herramienta de desarrollo y construcción.
- TypeScript en modo estricto.
- Componentes React responsables exclusivamente de la presentación y la interacción.
- Separación entre componentes, funcionalidades, hooks, servicios y estado de interfaz.
- El frontend no debe implementar algoritmos costosos ni duplicar lógica que corresponda a Rust.
- Ningún componente debe invocar directamente comandos Tauri de forma desorganizada.

### Backend

- Rust integrado mediante Tauri v2.
- Separación entre los adaptadores IPC, la lógica de aplicación y el núcleo computacional.
- La lógica central debe poder probarse sin iniciar Tauri.
- Los algoritmos de procesamiento, transformaciones, cálculos y operaciones intensivas deben residir en Rust.
- El backend debe administrar correctamente concurrencia, errores y estado compartido.
- No introducir abstracciones innecesarias ni sobrearquitecturar el proyecto.

### Comunicación

React y Rust deben comunicarse mediante las APIs oficiales de Tauri v2.

La comunicación debe estar centralizada en una capa de integración bien definida.

No implementar un servidor HTTP local para comunicar ambos lados. No introducir WebSockets, sockets TCP ni mecanismos alternativos cuando IPC ya satisface las necesidades.

## 2. Organización del proyecto

Organiza el frontend aproximadamente de esta manera:

src/
  app/
    App.tsx
  components/
  features/
  hooks/
  lib/
    tauri/
      commands.ts
      events.ts
      types.ts
  styles/
  main.tsx

Organiza el backend Rust de esta manera:

src-tauri/
  src/
    commands/
      mod.rs
    core/
      mod.rs
    models/
      mod.rs
    error.rs
    lib.rs
    main.rs

  capabilities/
  Cargo.toml
  tauri.conf.json

Adapta esta estructura cuando existan razones técnicas justificadas.

No crees archivos vacíos únicamente para completar el árbol.

### Responsabilidades

**Frontend:**
- app/: composición de la aplicación.
- components/: componentes reutilizables.
- features/: funcionalidades y sus componentes.
- hooks/: hooks de React.
- lib/tauri/: integración con el backend.
- styles/: estilos globales.

**Backend:**
- commands/: funciones expuestas a través de IPC.
- core/: lógica computacional independiente de Tauri.
- models/: estructuras de datos y DTO.
- error.rs: errores internos y su representación pública.
- lib.rs: configuración y registro de comandos.

Los comandos Tauri deben actuar como adaptadores entre la comunicación IPC y la lógica de Rust. No deben contener los algoritmos principales.

Inicialmente mantén el núcleo como módulos Rust independientes dentro de src-tauri. Extrae un crate separado solamente cuando exista una justificación real de reutilización, compilación o mantenimiento. No conviertas innecesariamente el proyecto en un workspace complejo.

## 3. Arquitectura IPC

Establece una capa de comunicación bien definida.

### Commands

Utiliza el mecanismo invoke de Tauri para operaciones request-response.

Ejemplo conceptual:

Frontend:
- Importar una función tipada desde lib/tauri/commands.ts.
- Ejecutar la operación mediante invoke.
- Recibir un resultado tipado.
- Gestionar correctamente estados de carga y errores.

Backend:
- Registrar el comando con #[tauri::command].
- Validar los argumentos recibidos.
- Delegar el trabajo al módulo correspondiente.
- Retornar Result con un resultado serializable o un error controlado.

No permitir que los componentes React dependan directamente de los nombres internos de los comandos Rust.

### Events

Utiliza el sistema de eventos para notificaciones sencillas cuando exista una necesidad real.

Gestiona correctamente el registro y la eliminación de listeners en React mediante useEffect y su función de limpieza.

No utilices eventos como mecanismo general de transferencia de grandes volúmenes de información.

### Channels

Prepara una estrategia basada en Tauri Channels para operaciones que necesiten transmitir:
- Progreso de procesamiento.
- Resultados parciales.
- Datos por bloques.
- Flujos ordenados de información.

No implementes canales innecesarios si todavía no existe ninguna funcionalidad que los requiera.

### Contratos de datos

- Utiliza Serde en Rust.
- Define estructuras de entrada y salida explícitas.
- Mantén correspondencia entre DTO de Rust y tipos de TypeScript.
- Evita utilizar `any` en TypeScript.
- Evita conversiones inseguras y tipos genéricos innecesarios.
- Considera generación automática de tipos solamente cuando aporte un beneficio real y sea compatible con la versión instalada de Tauri.

## 4. Rendimiento y concurrencia

Esta sección es especialmente importante.

El objetivo no es simplemente escribir código Rust, sino utilizarlo correctamente para conseguir una aplicación eficiente.

Establece las siguientes reglas:

1. No ejecutar cálculos intensivos dentro de componentes React.
2. No ejecutar trabajo CPU-bound directamente en el hilo principal.
3. No ejecutar cálculos prolongados bloqueantes dentro del executor asíncrono.
4. Utilizar comandos async cuando corresponda.
5. Utilizar `tauri::async_runtime::spawn_blocking` para operaciones CPU-bound síncronas que deban ejecutarse fuera del executor.
6. Evaluar Rayon para paralelización de cálculos cuando exista una necesidad demostrable.
7. Controlar la concurrencia cuando se ejecuten numerosos trabajos simultáneamente.
8. Evitar copias innecesarias de grandes estructuras de datos.
9. Evitar transferencias JSON masivas entre React y Rust.
10. Procesar los datos en Rust y devolver únicamente los resultados necesarios para la interfaz.
11. Utilizar canales para transferencias progresivas cuando corresponda.
12. Evitar bloqueos prolongados y gestionar correctamente el estado compartido.

No utilices paralelización, SIMD, unsafe ni optimizaciones prematuras sin una justificación técnica.

La elección de técnicas de optimización debe depender del perfil real del trabajo.

No confundas operaciones asíncronas de I/O con operaciones intensivas de CPU.

## 5. Estado y errores

### Estado

- Utiliza el sistema de estado de Tauri cuando sea necesario compartir información entre comandos.
- Evita variables globales mutables.
- Utiliza Arc, Mutex o RwLock únicamente cuando corresponda.
- No mantengas locks durante cálculos prolongados.
- No dupliques innecesariamente el estado del backend en React.

### Errores

Implementa una estrategia de errores consistente.

- Utiliza `Result` en las operaciones que puedan fallar.
- Considera `thiserror` para los errores internos.
- Convierte los errores internos en respuestas IPC comprensibles.
- No utilices unwrap() o expect() en operaciones que puedan fallar durante la ejecución normal.
- El frontend debe recibir errores identificables y poder mostrarlos apropiadamente.
- No ocultes errores mediante valores predeterminados silenciosos.

## 6. Seguridad

Respeta el modelo de seguridad de Tauri v2.

- Mantén una Content Security Policy adecuada.
- Define capabilities con los permisos mínimos necesarios.
- No concedas permisos de filesystem, shell o acceso al sistema que no sean necesarios.
- No expongas indiscriminadamente APIs nativas.
- Valida nuevamente en Rust toda entrada procedente del frontend.
- No confíes en que una validación realizada en React sea suficiente.
- Evita exponer rutas arbitrarias del sistema de archivos.
- No introduzcas plugins adicionales sin necesidad.

El frontend debe tener acceso únicamente a las capacidades que realmente necesita.

## 7. Herramientas y calidad

Inspecciona las herramientas que ya incorpora la plantilla antes de instalar otras.

Configura o verifica:

### Frontend

- TypeScript strict.
- ESLint.
- Scripts de desarrollo y construcción.
- Verificación de tipos.
- Testing con Vitest si todavía no existe una infraestructura equivalente.

### Rust

- rustfmt.
- Clippy.
- Tests unitarios.
- Gestión coherente de dependencias.
- Dependencias actualizadas y compatibles con Tauri v2.

No agregues Redux, Zustand, TanStack Query u otras librerías de infraestructura sin una necesidad concreta.

Evita añadir dependencias para tareas que puedan resolverse adecuadamente con las herramientas existentes.

## 8. Prueba funcional de integración

Implementa una pequeña prueba vertical que demuestre que toda la arquitectura funciona.

Debe incluir:

1. Una función de Rust expuesta como comando Tauri.
2. Un módulo independiente que implemente su operación.
3. Un wrapper tipado en TypeScript.
4. Una llamada desde un componente React.
5. Presentación del resultado recibido.
6. Gestión de errores.

Como ejemplo, puedes implementar una operación de cálculo de estadísticas sobre un conjunto de números.

La operación debe residir en el núcleo Rust y no en React.

La prueba debe permitir verificar que:
- React puede enviar argumentos a Rust.
- Rust ejecuta la operación.
- Rust devuelve una respuesta.
- TypeScript recibe el resultado.
- La interfaz muestra correctamente la información.

Esta demostración es exclusivamente una prueba de arquitectura. No la presentes como benchmark ni inventes mejoras de rendimiento.

No implementes funcionalidades adicionales fuera de este alcance.

## 9. Documentación

Genera un documento `docs/ARCHITECTURE.md` que explique:

- Arquitectura general.
- Responsabilidades del frontend.
- Responsabilidades del backend.
- Funcionamiento de IPC.
- Diferencias entre Commands, Events y Channels.
- Estrategia de procesamiento intensivo.
- Gestión de errores.
- Gestión de estado.
- Seguridad y capabilities.
- Convenciones para añadir nuevas funcionalidades.

Actualiza README.md con:
- Descripción del proyecto.
- Requisitos de desarrollo.
- Instalación.
- Ejecución en modo desarrollo.
- Construcción de la aplicación.
- Tests y verificaciones.
- Referencia a la documentación arquitectónica.

## 10. Fases de trabajo y criterios de aceptación

No ejecutes todo de forma desorganizada. Trabaja mediante fases verificables.

### Fase 1 — Inspección y configuración

- Inspeccionar completamente la plantilla.
- Comprobar las versiones instaladas.
- Verificar configuración de React, Vite, TypeScript y Tauri.
- Identificar dependencias y scripts existentes.
- Corregir configuraciones que sean necesarias.

Criterio de aceptación: el proyecto original funciona correctamente y sus herramientas están verificadas.

### Fase 2 — Organización arquitectónica

- Crear la estructura de directorios.
- Separar comandos y lógica central.
- Configurar los tipos y contratos.
- Crear la capa de integración IPC del frontend.
- Configurar la gestión de errores.

Criterio de aceptación: la estructura está implementada y la separación de responsabilidades es efectiva.

### Fase 3 — Integración React-Rust

- Crear el comando de demostración.
- Implementar la operación correspondiente en Rust.
- Exponerla a través de IPC.
- Consumirla desde React.
- Mostrar el resultado.
- Gestionar posibles errores.

Criterio de aceptación: la comunicación real entre frontend y backend funciona.

### Fase 4 — Rendimiento y calidad

- Revisar los puntos de bloqueo potenciales.
- Verificar que las operaciones CPU-bound no bloqueen la interfaz.
- Revisar serialización y tamaño de los datos IPC.
- Ejecutar las pruebas.
- Ejecutar las verificaciones estáticas.

Criterio de aceptación: todas las verificaciones disponibles finalizan correctamente.

### Fase 5 — Documentación

- Documentar la arquitectura.
- Actualizar el README.
- Explicar cómo incorporar nuevas funciones Rust.
- Explicar cómo exponerlas de forma segura mediante IPC.

Criterio de aceptación: otro desarrollador puede comprender y extender la arquitectura sin depender de explicaciones externas.

## 11. Verificaciones obligatorias

Ejecuta y verifica, según los scripts disponibles:

Frontend:

- `pnpm run build`
- `pnpm run lint`
- `pnpm exec tsc --noEmit`
- `pnpm run test`

Rust:

- `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check`
- `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings`
- `cargo test --manifest-path src-tauri/Cargo.toml`

Integración:

- `pnpm tauri dev`

Adapta los comandos cuando los scripts reales difieran. No declares una prueba superada sin haberla ejecutado.

Si algo falla, investiga y corrige el problema antes de darlo por terminado.

## 12. Restricciones importantes

- No sustituir Tauri v2 por Tauri v1.
- No migrar React a otro framework.
- No introducir un backend Node.js.
- No introducir comunicación HTTP innecesaria.
- No crear un segundo proceso Rust independiente sin una necesidad justificada.
- No mezclar lógica de negocio con los comandos Tauri.
- No introducir dependencias innecesarias.
- No implementar funcionalidades de negocio que no hayan sido solicitadas.
- No sobrearquitecturar el proyecto.
- No realizar optimizaciones sin justificación.
- No ocultar errores de compilación o pruebas.
- No realizar refactorizaciones destructivas de archivos que ya funcionen sin justificarlo.

Consulta prioritariamente la documentación oficial actual de Tauri v2, Rust y las herramientas utilizadas. No inventes APIs ni utilices ejemplos de Tauri v1.

## Resultado esperado

Al finalizar quiero tener una base técnica de aplicación de escritorio que permita desarrollar funcionalidades utilizando:

- React + TypeScript para toda la experiencia visual.
- Rust para toda la lógica que requiera rendimiento y acceso nativo.
- Tauri v2 como infraestructura de escritorio e IPC.
- Una arquitectura modular, comprobable y extensible.
- Una separación clara entre presentación, comunicación y procesamiento.

Entrega un informe final que incluya:

1. Arquitectura implementada.
2. Estructura final de directorios.
3. Dependencias añadidas y justificación.
4. Funcionamiento de la comunicación IPC.
5. Decisiones técnicas de rendimiento.
6. Pruebas ejecutadas y resultados reales.
7. Problemas encontrados y soluciones.
8. Comandos para ejecutar y construir la aplicación.
9. Limitaciones o decisiones pendientes.

No consideres terminado el trabajo hasta demostrar que la aplicación compila, se ejecuta y que React puede comunicarse correctamente con Rust.
```

L2 (decisiones del orquestador, inspección inicial):
- Template: Tauri v2 (`tauri 2`, `@tauri-apps/api ^2`), React 19, Vite 8, TS 6, Rust 1.98, bun 1.4 como gestor (bun.lock + `beforeDevCommand: bun run dev`). Se adaptan los comandos de S12 a bun.
- No hay repositorio git: sin commits de unidad de trabajo hasta que el humano decida inicializarlo.
- No existían ESLint ni Vitest. `tsc` directo funciona; `bun run build` baseline OK.
- `events.ts` y Channels no se implementan: no hay necesidad real todavía (S2/S6). Se documenta la receta en ARCHITECTURE.md y se justifica en el informe.
- `tauri-plugin-opener` se elimina (sin uso) y la capability queda en `core:default` (S8).

L3 (decisión humana, 2026-12-02): el humano autorizó inicializar git y usar commits por unidad de trabajo. Commit base `90f9acb` con el template + este documento; `src-tauri/` queda fuera del commit base porque T3 estaba en vuelo.
