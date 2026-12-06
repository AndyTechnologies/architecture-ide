use ron::Error as RonError;
use ron::error::SpannedError;
use serde::{Deserialize, Serialize};
use std::io;
use thiserror::Error;

/// Errores que pueden surgir en la capa de comandos IPC.
/// Se serializan al frontend como `{ code, message }` (S13).
#[derive(Debug, Error)]
pub enum AppError {
    #[error("empty input")]
    EmptyInput,
    #[error("non finite value at index {idx}")]
    NonFiniteValue { idx: usize },
    #[error("too many values (max 1_000_000)")]
    TooManyValues,
    #[error("internal error: {message}")]
    Internal { message: String },
    #[error("io error: {0}")]
    Io(#[from] io::Error),
    #[error("ron error: {0}")]
    Ron(#[from] RonError),
    #[error("ron spanned error: {0}")]
    RonSpanned(#[from] SpannedError),
    #[error("walk error: {0}")]
    #[expect(dead_code)]
    Walk(String),
}

/// Serializable version of AppError for IPC.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "code", content = "message")]
pub enum AppErrorIpc {
    EmptyInput,
    NonFiniteValue { idx: usize },
    TooManyValues,
    Internal { message: String },
    Io { message: String },
    Ron { message: String },
    RonSpanned { message: String },
    Walk { message: String },
}

impl AppError {
    /// Convert to IPC-serializable error.
    pub fn to_ipc(&self) -> AppErrorIpc {
        match self {
            AppError::EmptyInput => AppErrorIpc::EmptyInput,
            AppError::NonFiniteValue { idx } => AppErrorIpc::NonFiniteValue { idx: *idx },
            AppError::TooManyValues => AppErrorIpc::TooManyValues,
            AppError::Internal { message } => AppErrorIpc::Internal {
                message: message.clone(),
            },
            AppError::Io(e) => AppErrorIpc::Io {
                message: e.to_string(),
            },
            AppError::Ron(e) => AppErrorIpc::Ron {
                message: e.to_string(),
            },
            AppError::RonSpanned(e) => AppErrorIpc::RonSpanned {
                message: e.to_string(),
            },
            AppError::Walk(e) => AppErrorIpc::Walk { message: e.clone() },
        }
    }
}

#[cfg(test)]
impl AppErrorIpc {
    pub fn to_tuple(&self) -> (String, String) {
        match self {
            AppErrorIpc::EmptyInput => ("empty_input".into(), "empty input".into()),
            AppErrorIpc::NonFiniteValue { idx } => (
                "non_finite_value".into(),
                format!("non finite value at index {}", idx),
            ),
            AppErrorIpc::TooManyValues => (
                "too_many_values".into(),
                "too many values (max 1_000_000)".into(),
            ),
            AppErrorIpc::Internal { .. } => ("internal".into(), "internal error".into()),
            AppErrorIpc::Io { message } => ("io_error".into(), message.clone()),
            AppErrorIpc::Ron { message } => ("ron_error".into(), message.clone()),
            AppErrorIpc::RonSpanned { message } => ("ron_error".into(), message.clone()),
            AppErrorIpc::Walk { message } => ("walk_error".into(), message.clone()),
        }
    }
}

impl AppError {
    /// Convierte este error en un par (code, message) serializable al frontend.
    #[cfg(test)]
    #[allow(dead_code)]
    pub fn to_ipc_tuple(&self) -> (String, String) {
        self.to_ipc().to_tuple()
    }
}
