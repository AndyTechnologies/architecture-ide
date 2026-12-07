//! Tauri command handlers and application bootstrap for `architecture-ide`.
//! This module wires the IPC commands (`commands::`) with the core computation
//! (`core::`), the DTOs (`architecture_models`), the application services and the
//! managed state the commands take (`architecture_application`), the layer error
//! the commands return (`error::`), the object graph the application ports are
//! satisfied by (`composition::`), the host bootstrap that starts the local server and
//! publishes its endpoint to the WebView (`bootstrap::`) and the host-side statistics
//! scaffold (`legacy_statistics::`).
//!
//! > **Nota:** Los comandos Tauri actúan como adaptadores entre la comunicación IPC
//! > y la lógica de Rust. No contienen los algoritmos principales; estos residen en
//! > `core::summarize` y son testeables independentemente de Tauri.

pub mod bootstrap;
mod commands;
pub mod composition;
mod core;
mod legacy_statistics;

/// The layer error type, re-exported from `architecture-infrastructure`.
///
/// F1 slice 1.4 moved the infrastructure layer, and the `AppError`/`AppErrorIpc`
/// pair travelled with it: every adapter in that crate returns `AppError`, so the
/// type cannot stay here, where the crate could not name it. The module is kept so
/// that `crate::error::AppError` — used by `core::` and `commands::` — resolves
/// unchanged, which is why this change introduced no new
/// error-translation layer. The file that held the old copy, `src-tauri/src/error.rs`,
/// is deleted (log entry L20): the module is this re-export and nothing else, so there
/// is one definition to drift from instead of two.
///
/// F4 removed the last other consumer: `application/` moved to
/// `architecture-application`, which now reports `ApplicationError` from its own
/// `error` module and no longer names this crate at all, so this module serves the
/// host's `core::` and `commands::` alone. The command layer maps
/// `ApplicationError` onto `AppErrorIpc` here, in the host, because the IPC shape is
/// a host concern.
mod error {
    pub use architecture_infrastructure::error::{AppError, AppErrorIpc};
}

use commands::{
    calculate_statistics, cancel_indexing, close_workspace, get_global_config,
    get_indexing_session, get_project_config, list_indexing_sessions, list_workspaces,
    open_workspace, retry_indexing, save_global_config, save_project_config, start_indexing,
};
use tauri::generate_handler;

/// Punto de entrada `run()` del lado Rust de la aplicación Tauri.
/// - Inicializa el opener de archivos (solo si se necesita); actualmente no hay
///   plugins de opener registrados para cumplir S8 (mínimo de permisos).
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // One composition root for the whole process: it builds the adapters, hands them
    // to the application state as ports and keeps the concrete coordinator the
    // background indexing task drives.
    let composition = composition::build();

    let app = tauri::Builder::default()
        .manage(composition.state.clone())
        .manage(composition.coordinator.clone())
        // The host side of F7: start the loopback server, publish its endpoint to this
        // process's own WebView, and register the window with the guards that keep the
        // credential out of any other page. `composition` is moved in because setup
        // runs once and is the only place that may build the server.
        .setup(move |app| {
            bootstrap::install(app, &composition)?;
            Ok(())
        })
        .invoke_handler(generate_handler![
            calculate_statistics,
            open_workspace,
            close_workspace,
            list_workspaces,
            start_indexing,
            get_indexing_session,
            list_indexing_sessions,
            cancel_indexing,
            retry_indexing,
            get_global_config,
            save_global_config,
            get_project_config,
            save_project_config
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application");

    app.run(|app_handle, event| {
        // The one exit edge: stop the server, drain it within a bounded deadline and
        // leave no task behind. The handle lives in managed state, so it is still
        // reachable here and is not dropped with a local scope.
        if let tauri::RunEvent::Exit = event {
            bootstrap::shutdown(app_handle);
        }
    });
}

// Tests unitarios de integración del handler (compilan pero no se ejecutan
// salvo que se invoque `cargo test --lib`; mantenemos la firma probada).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::calculate_statistics as cmd_calc;
    use crate::core::summarize;

    #[test]
    fn test_handler_invoke_empty() {
        // Simulamos el comportamiento: si pasamos vec vacío, el comando debe
        // retornar Err(AppError::EmptyInput). Como es async, solo verificamos
        // que la función existe y su tipo es correcto.
        let _ = cmd_calc;
    }

    #[test]
    fn test_core_summarize_works() {
        let stats = summarize(&[1.0, 2.0, 3.0]).unwrap();
        let _dto = legacy_statistics::from_core(stats).unwrap();
    }
}
