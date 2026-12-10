//! The layer error type and its IPC projection.
//!
//! `AppError` travelled with the infrastructure layer in F1 slice 1.4: every
//! adapter in this crate returns it, so it cannot stay in the desktop host, which
//! is the crate that depends on this one. `InfrastructureError` in the F0.2 error
//! table is this type's role; the rename belongs to the error-boundary phase (S5),
//! not to the move, so the name the call sites already use is kept.
//!
//! `AppErrorIpc` is the serialisable `{ code, message }` shape the host's command
//! layer returns. It lives beside the error it projects so the mapping has exactly
//! one owner, and it carries no Tauri or IPC-framework type: it is plain
//! `Serialize`/`Deserialize`.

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
    Walk(String),
    /// A mutex in this crate was poisoned: a thread panicked while it held the guard,
    /// so the state behind it may be half-written.
    ///
    /// The lock is named — never the state it protects — because the name is what a
    /// local log needs to identify the offending structure, and it is a constant, so
    /// it cannot carry a path, a configuration value or a client's input with it
    /// (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §4). The IPC projection is
    /// [`AppErrorIpc::Internal`] on purpose: a poisoned store is a server defect and
    /// the IPC surface must not widen to describe it (`ERROR-BOUNDARIES.md` §3.1).
    #[error("lock poisoned: {lock}")]
    PoisonedLock { lock: &'static str },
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
            // The poison is reported as the one `internal` code the IPC surface
            // already has, so a frontend that branches on codes needs no new branch.
            // The lock's name travels in the message field for the local log and is
            // dropped by [`AppErrorIpc::to_tuple`], which is what the command layer
            // exposes.
            AppError::PoisonedLock { lock } => AppErrorIpc::Internal {
                message: format!("lock poisoned: {lock}"),
            },
        }
    }
}

impl AppErrorIpc {
    /// The `(code, message)` projection the host's command tests assert on.
    ///
    /// This was a `#[cfg(test)]` impl in the host while `AppErrorIpc` lived there.
    /// The type is this crate's now, so the mapping has to be compiled here to stay
    /// reachable from the host's tests — keeping one owner for it instead of a copy
    /// in the caller. `to_ipc_tuple`, which had no users at all, did not travel.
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #30 (H4): a poisoned lock reaches the command layer as the one `internal`
    /// code the IPC surface already has, so a frontend that branches on codes needs no
    /// new branch — and the lock's name, local detail, is dropped by the tuple the
    /// command layer exposes.
    #[test]
    fn a_poisoned_lock_projects_to_the_existing_internal_code() {
        let projected = AppError::PoisonedLock {
            lock: "session bus state",
        }
        .to_ipc();

        assert_eq!(
            projected,
            AppErrorIpc::Internal {
                message: "lock poisoned: session bus state".to_string(),
            }
        );
        assert_eq!(
            projected.to_tuple(),
            ("internal".to_string(), "internal error".to_string())
        );
    }
}
