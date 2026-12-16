//! Process bootstrap for `architecture-ide`.
//!
//! This crate is the composition root: it builds the object graph the application
//! ports are satisfied by (`composition::`) and starts the host bootstrap that opens
//! the local server and publishes its endpoint to the WebView (`bootstrap::`).
//!
//! The host declares no business command. F9 retired the thirteen Tauri command
//! adapters that carried the business over IPC, together with the statistics scaffold
//! (`core::`, `legacy_statistics::`) that existed only to serve one of them. The engine
//! is reached over gRPC, through the transport in `architecture-transport-grpc`, and
//! nothing in the frontend invokes a command of ours.

pub mod bootstrap;
pub mod composition;
pub mod indexing_task_launcher;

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
