//! The protobuf ↔ application boundary.
//!
//! Every conversion in one direction lives here: a generated message becomes the
//! value the application's public surface names, and the application's answer
//! becomes a generated message. The service implementations call these functions
//! and contain no field mapping of their own, so a contract change has one place to
//! land.
//!
//! # Why this crate names domain types
//!
//! `architecture-application`'s boundary is domain typed: its workspace use cases
//! take and return `architecture_domain::Workspace`. Converting a
//! `proto.architecture.v1.Workspace` therefore requires naming
//! `architecture_domain::Workspace` here, which is the edge amendment recorded in
//! `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3 and in log entry L32. It is not hidden by
//! re-exporting domain types through `architecture-models` — a crate this one does not
//! depend on: that would keep the import path looking clean while the dependency
//! stayed real.
//!
//! # Validation
//!
//! The validators in this module are transport-level only: an empty identifier, a
//! blank path, an embedded NUL. Whether a path exists, is a directory or can be
//! canonicalised is the application's decision — the transport must not duplicate
//! it, and the tests prove a refused request never reaches the use case.
//!
//! [`config`] is the one module that also decides **which** use case a request
//! addresses: `ConfigService` has one pair of RPCs for two scopes, so the scope
//! dispatch and the oneof/target match are validated there, before the service calls
//! anything.

pub mod config;
pub mod indexing;
pub mod workspace;

use crate::generated::IgnoreConfiguration;
use architecture_domain::{IgnoreConfig, Timestamp};

/// Render a domain ignore configuration as the shared `IgnoreConfiguration` message.
///
/// It lives here, beside [`timestamp_to_proto`], because it is a `common.proto`
/// vocabulary type with two consumers in different modules: the workspace response
/// and a project configuration. Both call sites go through this one function, so the
/// five-field mapping and its field order have a single definition.
pub fn ignore_config_to_proto(config: &IgnoreConfig) -> IgnoreConfiguration {
    IgnoreConfiguration {
        use_gitignore: config.use_gitignore,
        use_ignore: config.use_ignore,
        use_archide_ignore: config.use_archide_ignore,
        custom_patterns: config.custom_patterns.clone(),
    }
}

/// Render a domain instant as the well-known `google.protobuf.Timestamp`.
///
/// The domain stores milliseconds since the epoch; the wire type stores seconds plus
/// nanos. The division is exact for the millisecond grid the domain guarantees.
pub fn timestamp_to_proto(timestamp: Timestamp) -> prost_types::Timestamp {
    let millis = timestamp.as_millis();
    prost_types::Timestamp {
        // A timestamp beyond `i64` seconds is not representable on the wire; it is
        // saturated rather than wrapped, which keeps the ordering of the extremes
        // instead of producing a negative instant.
        seconds: i64::try_from(millis / 1_000).unwrap_or(i64::MAX),
        nanos: millis_to_nanos(millis % 1_000),
    }
}

/// Render an optional domain instant, preserving "never happened" as absence.
pub fn optional_timestamp_to_proto(timestamp: Option<Timestamp>) -> Option<prost_types::Timestamp> {
    timestamp.map(timestamp_to_proto)
}

fn millis_to_nanos(millis: u64) -> i32 {
    // `millis % 1_000` is at most 999, so the product is at most 999_000_000: it
    // fits `i32` and the cast is exact.
    i32::try_from(millis * 1_000_000).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Milliseconds become seconds plus nanos exactly, and the worst-case
    /// sub-second value still fits the wire field.
    #[test]
    fn a_domain_instant_becomes_seconds_and_nanos() {
        assert_eq!(
            timestamp_to_proto(Timestamp::from_millis(1_700_000_000_123)),
            prost_types::Timestamp {
                seconds: 1_700_000_000,
                nanos: 123_000_000,
            }
        );
        assert_eq!(
            timestamp_to_proto(Timestamp::from_millis(1_700_000_000_999)),
            prost_types::Timestamp {
                seconds: 1_700_000_000,
                nanos: 999_000_000,
            }
        );
        assert_eq!(
            timestamp_to_proto(Timestamp::EPOCH),
            prost_types::Timestamp {
                seconds: 0,
                nanos: 0,
            }
        );
    }

    /// Absence stays absence: a workspace that was never indexed must not claim the
    /// epoch.
    #[test]
    fn an_absent_instant_stays_absent() {
        assert_eq!(optional_timestamp_to_proto(None), None);
        assert_eq!(
            optional_timestamp_to_proto(Some(Timestamp::EPOCH)),
            Some(prost_types::Timestamp {
                seconds: 0,
                nanos: 0,
            })
        );
    }
}
