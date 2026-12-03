use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errores que pueden surgir en la capa de comandos IPC.
/// Se serializan al frontend como `{ code, message }` (S13).
#[derive(Debug, Clone, PartialEq, Error, Serialize, Deserialize)]
#[serde(tag = "code", content = "message")]
pub enum AppError {
    #[error("empty input")]
    EmptyInput,
    #[error("non finite value at index {idx}")]
    NonFiniteValue { idx: usize },
    #[error("too many values (max 1_000_000)")]
    TooManyValues,
    #[error("internal error: {message}")]
    Internal { message: String },
}

impl AppError {
    /// Convierte este error en un par (code, message) serializable al frontend.
    #[cfg(test)]
    pub fn to_ipc(&self) -> (String, String) {
        match self {
            AppError::EmptyInput => ("empty_input".into(), "empty input".into()),
            AppError::NonFiniteValue { idx } => (
                "non_finite_value".into(),
                format!("non finite value at index {}", idx),
            ),
            AppError::TooManyValues => (
                "too_many_values".into(),
                "too many values (max 1_000_000)".into(),
            ),
            AppError::Internal { .. } => {
                // Para internal, el mensaje público es genérico; los detalles se loguean en Rust.
                ("internal".into(), "internal error".into())
            }
        }
    }
}
