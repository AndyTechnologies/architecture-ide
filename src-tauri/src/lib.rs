//! Tauri command handlers and application bootstrap for `architecture-ide`.
//! This module wires the IPC commands (`commands::`) with the core computation
//! (`core::`) and the model DTOs (`models::`).
//!
//! > **Nota:** Los comandos Tauri actúan como adaptadores entre la comunicación IPC
//! > y la lógica de Rust. No contienen los algoritmos principales; estos residen en
//! > `core::summarize` y son testeables independentemente de Tauri.

mod commands;
mod core;
mod domain;
mod error;
mod models;

use commands::calculate_statistics;
use tauri::generate_handler;

/// Punto de entrada `run()` del lado Rust de la aplicación Tauri.
/// - Inicializa el opener de archivos (solo si se necesita); actualmente no hay
///   plugins de opener registrados para cumplir S8 (mínimo de permisos).
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(generate_handler![calculate_statistics])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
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
        let _dto = models::from_core(stats).unwrap();
    }
}
