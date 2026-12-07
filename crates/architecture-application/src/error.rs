//! The application layer's error type.
//!
//! RFC-002's error boundaries (S5) put the translation here: the application
//! turns an adapter failure into a *use-case* failure, so the variants name what
//! the application could not do rather than which mechanism failed. Before F4 the
//! services returned the infrastructure layer's `AppError` through a crate-private
//! re-export; that shim is gone together with the edge it needed (log entry L27).
//!
//! The type is written by hand: `Display` and `std::error::Error` are implemented
//! below, so the crate gains no `thiserror` (or any other) dependency for it.
//!
//! Sanitisation, as far as this layer is concerned: [`ApplicationError::Port`]
//! carries a message and nothing else. There is no `io::Error`, no parser error and
//! no path-typed field, so a caller cannot reach a filesystem path or a mechanism
//! through this type; whatever path an adapter chose to name in its message is the
//! adapter's own reporting decision, unchanged from before the inversion.

use crate::ports::PortError;
use std::error::Error;
use std::fmt;

/// A failure of a use case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplicationError {
    /// The thing the use case names does not exist: an unopened workspace, or a
    /// session the adapter no longer holds.
    NotFound { message: String },
    /// The use case is not available in the current state — a second indexing
    /// session for a workspace that has an active one, or an operation this slice
    /// has not implemented yet.
    InvalidState { message: String },
    /// An adapter failed. The message is the adapter's, kept verbatim so the
    /// caller sees exactly what it saw before the ports existed.
    Port { message: String },
}

impl fmt::Display for ApplicationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApplicationError::NotFound { message } => write!(formatter, "not found: {message}"),
            ApplicationError::InvalidState { message } => {
                write!(formatter, "invalid state: {message}")
            }
            // No prefix: the adapter already phrased the failure for a human, and
            // this variant exists to carry that text across the port boundary.
            ApplicationError::Port { message } => formatter.write_str(message),
        }
    }
}

impl Error for ApplicationError {}

impl From<PortError> for ApplicationError {
    fn from(error: PortError) -> Self {
        ApplicationError::Port {
            message: error.message().to_string(),
        }
    }
}
