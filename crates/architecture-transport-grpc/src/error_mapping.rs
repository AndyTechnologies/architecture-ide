//! The transport's single error conversion point.
//!
//! `docs/rfc/f0.2/ERROR-BOUNDARIES.md` §3.1 and §4 fix this layer's job: an
//! application failure becomes a gRPC status plus an ASCII `error-code` metadata
//! entry, the code is the stable discriminator a client branches on, and the message
//! is either a fixed constant or a value the client already supplied. Nothing else
//! in this crate builds a [`Status`], so the sanitisation rule has one place to
//! hold.
//!
//! # Sanitisation
//!
//! [`application_status`] **never** formats the application's message. An
//! `ApplicationError::Port` carries the adapter's own text, which may name a
//! filesystem path, a RON fragment or an `io::Error`; that text is for the local log,
//! not for the client (`ERROR-BOUNDARIES.md` §4 rule 3–6). Every message below is a
//! constant, and the tests assert that a path in an adapter message does not reach
//! the wire.

use architecture_application::ApplicationError;
use architecture_application::session_event::WatchError;
use tonic::metadata::{MetadataMap, MetadataValue};
use tonic::{Code, Status};

/// The metadata key every failing call carries, beside the gRPC status.
///
/// The value is the proto `ErrorCode` enum value's name with the `ERROR_CODE_`
/// prefix removed and lower-cased (`proto/architecture/v1/common.proto`), so the
/// wire token and the enum are one fact.
pub const ERROR_CODE_METADATA_KEY: &str = "error-code";

/// The allowlisted failure codes this server can emit.
///
/// The proto enum also carries `CANCELLED`, `UNAVAILABLE` and the other rows of the
/// mapping table; they are absent here because no operation in this slice produces
/// them. `architecture.v1.ErrorCode` remains the vocabulary; a code is added to this
/// enum with the operation that emits it (F6b/F6c), never in advance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    InvalidArgument,
    NotFound,
    FailedPrecondition,
    DeadlineExceeded,
    ResourceExhausted,
    Unauthenticated,
    PermissionDenied,
    Internal,
}

impl ErrorCode {
    /// The stable ASCII token attached as `error-code` metadata.
    pub const fn as_str(self) -> &'static str {
        match self {
            ErrorCode::InvalidArgument => "invalid_argument",
            ErrorCode::NotFound => "not_found",
            ErrorCode::FailedPrecondition => "failed_precondition",
            ErrorCode::DeadlineExceeded => "deadline_exceeded",
            ErrorCode::ResourceExhausted => "resource_exhausted",
            ErrorCode::Unauthenticated => "unauthenticated",
            ErrorCode::PermissionDenied => "permission_denied",
            ErrorCode::Internal => "internal",
        }
    }

    /// The coarse gRPC channel for this code.
    pub const fn grpc_code(self) -> Code {
        match self {
            ErrorCode::InvalidArgument => Code::InvalidArgument,
            ErrorCode::NotFound => Code::NotFound,
            ErrorCode::FailedPrecondition => Code::FailedPrecondition,
            ErrorCode::DeadlineExceeded => Code::DeadlineExceeded,
            ErrorCode::ResourceExhausted => Code::ResourceExhausted,
            ErrorCode::Unauthenticated => Code::Unauthenticated,
            ErrorCode::PermissionDenied => Code::PermissionDenied,
            ErrorCode::Internal => Code::Internal,
        }
    }
}

/// Build a status and attach its `error-code` metadata entry.
pub fn status(code: ErrorCode, message: impl Into<String>) -> Status {
    let mut metadata = MetadataMap::new();
    metadata.insert(
        ERROR_CODE_METADATA_KEY,
        MetadataValue::from_static(code.as_str()),
    );
    Status::with_metadata(code.grpc_code(), message, metadata)
}

/// The `ApplicationError` → `(status, code)` table (`ERROR-BOUNDARIES.md` §3.1).
///
/// The match is exhaustive on purpose: a new application variant cannot compile
/// without a decision here, which is stronger than an "unknown becomes internal"
/// fallback.
pub fn application_status(error: &ApplicationError) -> Status {
    match error {
        ApplicationError::NotFound { .. } => status(ErrorCode::NotFound, "resource not found"),
        ApplicationError::InvalidState { .. } => {
            status(ErrorCode::FailedPrecondition, "invalid state")
        }
        ApplicationError::Port { .. } => status(ErrorCode::Internal, "internal error"),
        // A poisoned store is the same row `application_status` already emitted for the
        // infrastructure's own poison failure before the variant existed: `INTERNAL` /
        // `internal` (`ERROR-BOUNDARIES.md` §3.1 and §5). The lock's name stays in the
        // local log, and the client is told the failure is internal.
        ApplicationError::Poisoned { .. } => poisoned_lock(),
    }
}

/// A request field the transport itself rejected. `field` is a name this crate
/// chooses, never client data.
pub fn invalid_argument(field: &'static str) -> Status {
    status(
        ErrorCode::InvalidArgument,
        format!("invalid argument: {field}"),
    )
}

/// The bearer credential is missing, malformed or wrong.
pub fn unauthenticated() -> Status {
    status(
        ErrorCode::Unauthenticated,
        "invalid or missing bearer token",
    )
}

/// Which header the explicit origin/host check refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeniedHeader {
    Origin,
    Host,
}

/// A foreign `Origin` or `Host`, refused before dispatch.
///
/// This is an explicit server check and not the CORS layer: the spike measured that
/// a foreign origin still receives `200` with no allow header, so only a check that
/// returns this status actually refuses the request (`LOCAL-SERVER-SECURITY.md`
/// §3.3, S-4/S-5).
pub fn permission_denied(header: DeniedHeader) -> Status {
    let message = match header {
        DeniedHeader::Origin => "origin not allowed",
        DeniedHeader::Host => "host not allowed",
    };
    status(ErrorCode::PermissionDenied, message)
}

/// A decoded request message above the configured limit.
///
/// tonic reports its own `OutOfRange` when the decode limit is hit; the observed code
/// is not `RESOURCE_EXHAUSTED` (`LOCAL-SERVER-SECURITY.md` §3.3 point 3, S-10), so
/// the status mapper rewrites it to the documented one. The message is a constant:
/// echoing the limit would describe the server's configuration to a client that
/// guessed wrong.
pub fn request_too_large() -> Status {
    status(
        ErrorCode::ResourceExhausted,
        "request message exceeds the configured size limit",
    )
}

/// A request that did not complete before the server's timeout.
pub fn deadline_exceeded() -> Status {
    status(ErrorCode::DeadlineExceeded, "deadline exceeded")
}

/// The session identifier names no session the server holds.
///
/// The message is a constant: the identifier the client sent is not echoed, because
/// a failure message is not a place to reflect client input back at it.
pub fn session_not_found() -> Status {
    status(ErrorCode::NotFound, "indexing session not found")
}

/// A session the use case just created could not be read back.
///
/// This is a server inconsistency, not a client error: the only way to reach it is a
/// coordinator that loses a session between creating it and reading it.
pub fn session_not_readable() -> Status {
    status(ErrorCode::Internal, "internal error")
}

/// The session state is behind a poisoned lock: a thread panicked while it held the
/// guard, so the state may be half-written.
///
/// This is the row `docs/rfc/f0.2/ERROR-BOUNDARIES.md` §3.1 already fixes for
/// `Poisoned` — `INTERNAL` with code `internal` — applied to the session contracts. The
/// two things that document forbids are exactly the two tempting answers here: a
/// poisoned store is not `NOT_FOUND` (§5, "must not be reported as `NOT_FOUND`") and
/// it is not an empty result, so a watch cannot be closed as if the session had ended.
/// The message is the same constant `application_status` emits for an infrastructure
/// failure and for the application's own poisoned registry, and the lock's name stays
/// in the local log (§4 rule 3).
pub fn poisoned_lock() -> Status {
    status(ErrorCode::Internal, "internal error")
}

/// The conditions `WatchIndexingSession` reports **before** the first message
/// (`docs/rfc/f0.2/STREAMING-PROTOCOL.md` §6, §11): an unknown session, a position the
/// session cannot satisfy, and — the one the bus can add — a state nobody can read.
///
/// The mapping is exhaustive on the watch error on purpose: a variant cannot compile
/// without a decision here, the same way [`application_status`] handles a new
/// application variant. The message for an out-of-range position is a constant and
/// does not echo the session's newest sequence: a client that asked for a position it
/// cannot have learns the rule, not the server's state.
pub fn watch_status(error: &WatchError) -> Status {
    match error {
        WatchError::SessionNotFound { .. } => session_not_found(),
        WatchError::SequenceOutOfRange { .. } => status(
            ErrorCode::InvalidArgument,
            "from_sequence is beyond the session's last sequence",
        ),
        // A third condition reached this table, and it is the one that is neither the
        // client's fault nor an absent resource.
        WatchError::Poisoned { .. } => poisoned_lock(),
    }
}

/// The watch was closed because the subscriber did not drain its queue (§7).
///
/// This is the one end of a stream that is a failure: an orderly terminal end closes
/// the stream with `OK`, while a lagged close is `RESOURCE_EXHAUSTED`. Neither touches
/// the session's cancellation token — disconnecting an observer is not cancelling the
/// work (§9).
pub fn watch_lagged() -> Status {
    status(
        ErrorCode::ResourceExhausted,
        "the subscription fell behind and was closed",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use architecture_application::session_event::WatchError;

    fn code_of(status: &Status) -> Option<String> {
        status
            .metadata()
            .get(ERROR_CODE_METADATA_KEY)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
    }

    /// Every application variant maps to the table's status and code, and none of
    /// them leaks its own message. This is the table-driven test
    /// `ERROR-BOUNDARIES.md` §6 asks for.
    #[test]
    fn the_application_error_table_is_mapped_and_sanitised() {
        let cases = [
            (
                ApplicationError::NotFound {
                    message: "workspace not open: /home/andy/secret-project".to_string(),
                },
                Code::NotFound,
                "not_found",
                "resource not found",
            ),
            (
                ApplicationError::InvalidState {
                    message: "session already active at /tmp/state.ron".to_string(),
                },
                Code::FailedPrecondition,
                "failed_precondition",
                "invalid state",
            ),
            (
                ApplicationError::Port {
                    message: "io error reading /home/andy/.config/architecture-ide/cache.ron"
                        .to_string(),
                },
                Code::Internal,
                "internal",
                "internal error",
            ),
            (
                // The lock's name is local detail: it may be logged and must not cross.
                ApplicationError::Poisoned { lock: "workspaces" },
                Code::Internal,
                "internal",
                "internal error",
            ),
        ];

        for (error, expected_code, expected_token, expected_message) in cases {
            let status = application_status(&error);
            assert_eq!(status.code(), expected_code);
            assert_eq!(code_of(&status).as_deref(), Some(expected_token));
            assert_eq!(status.message(), expected_message);
            assert!(
                !status.message().contains('/'),
                "no path may cross the boundary: {}",
                status.message()
            );
        }
    }

    /// The transport's own rejections carry the documented token too, because a
    /// client branches on the token and not on the message.
    #[test]
    fn transport_rejections_carry_their_allowlisted_code() {
        let cases = [
            (
                invalid_argument("root_path"),
                Code::InvalidArgument,
                "invalid_argument",
            ),
            (unauthenticated(), Code::Unauthenticated, "unauthenticated"),
            (
                permission_denied(DeniedHeader::Origin),
                Code::PermissionDenied,
                "permission_denied",
            ),
            (
                permission_denied(DeniedHeader::Host),
                Code::PermissionDenied,
                "permission_denied",
            ),
            (
                request_too_large(),
                Code::ResourceExhausted,
                "resource_exhausted",
            ),
            (
                deadline_exceeded(),
                Code::DeadlineExceeded,
                "deadline_exceeded",
            ),
        ];

        for (status, expected_code, expected_token) in cases {
            assert_eq!(status.code(), expected_code);
            assert_eq!(code_of(&status).as_deref(), Some(expected_token));
        }
    }

    /// The streaming table's rows: the rejections that arrive before the first message,
    /// the end that is a failure, and the poison that is neither.
    #[test]
    fn the_streaming_table_is_mapped_and_sanitised() {
        let missing = WatchError::SessionNotFound {
            session_id: architecture_domain::SessionId::from_string("sess-1".to_string()),
        };
        let out_of_range = WatchError::SequenceOutOfRange {
            requested: 9,
            last_sequence: 3,
        };
        let poisoned = WatchError::Poisoned {
            lock: "session bus state",
        };

        let cases = [
            (watch_status(&missing), Code::NotFound, "not_found"),
            (
                watch_status(&out_of_range),
                Code::InvalidArgument,
                "invalid_argument",
            ),
            (watch_status(&poisoned), Code::Internal, "internal"),
            (session_not_found(), Code::NotFound, "not_found"),
            (session_not_readable(), Code::Internal, "internal"),
            (poisoned_lock(), Code::Internal, "internal"),
            (
                watch_lagged(),
                Code::ResourceExhausted,
                "resource_exhausted",
            ),
        ];

        for (status, expected_code, expected_token) in cases {
            assert_eq!(status.code(), expected_code);
            assert_eq!(code_of(&status).as_deref(), Some(expected_token));
            assert!(
                !status.message().contains('/'),
                "no path may cross the boundary: {}",
                status.message()
            );
        }

        assert!(
            !watch_status(&out_of_range).message().contains('9')
                && !watch_status(&out_of_range).message().contains('3'),
            "the message states the rule and does not echo the server's position"
        );
        assert!(
            !watch_status(&missing).message().contains("sess-1"),
            "the message is a constant, not the identifier the client sent"
        );
    }

    /// A poisoned lock is not an absent resource and not an empty answer: it is the
    /// `internal` row of `ERROR-BOUNDARIES.md` §3.1, and the lock's name never crosses
    /// the boundary (§4 rule 3).
    #[test]
    fn a_poisoned_lock_is_internal_and_never_not_found() {
        let watch_error = WatchError::Poisoned {
            lock: "session bus state",
        };
        let before_the_stream = watch_status(&watch_error);
        let during_the_stream = poisoned_lock();

        for status in [before_the_stream, during_the_stream] {
            assert_eq!(status.code(), Code::Internal);
            assert_eq!(code_of(&status).as_deref(), Some("internal"));
            assert_eq!(status.message(), "internal error");
            assert!(
                !status.message().contains("session bus state"),
                "the lock's name is local detail: {}",
                status.message()
            );
        }
    }

    /// The code strings are the proto enum names lower-cased: that identity is what
    /// lets a client use one vocabulary for both.
    #[test]
    fn every_code_token_is_lowercase_ascii() {
        let codes = [
            ErrorCode::InvalidArgument,
            ErrorCode::NotFound,
            ErrorCode::FailedPrecondition,
            ErrorCode::DeadlineExceeded,
            ErrorCode::ResourceExhausted,
            ErrorCode::Unauthenticated,
            ErrorCode::PermissionDenied,
            ErrorCode::Internal,
        ];
        for code in codes {
            let token = code.as_str();
            assert!(
                token
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte == b'_'),
                "{token} is not a lowercase ASCII token"
            );
        }
    }
}
