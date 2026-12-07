//! Instant value type for the domain.

use serde::{Deserialize, Serialize};

/// An instant, as milliseconds since the Unix epoch (1970-01-01T00:00:00Z).
///
/// This is a value, not a clock: it carries no timezone, no calendar, no
/// formatting and no arithmetic beyond the ordering of its number. Reading the
/// wall clock and rendering a human-readable date are boundary concerns, so they
/// belong to the layers that talk to the outside world, not here. The wire form
/// is a plain integer: the millisecond count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Timestamp(u64);

impl Timestamp {
    /// The Unix epoch, a convenient zero.
    pub const EPOCH: Self = Self(0);

    /// Build an instant from a millisecond count.
    #[must_use]
    pub const fn from_millis(millis: u64) -> Self {
        Self(millis)
    }

    /// The millisecond count since the Unix epoch.
    #[must_use]
    pub const fn as_millis(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The wire form is a plain integer: no object wrapper, no string, no
    /// calendar fields. The same millisecond count survives the round trip.
    #[test]
    fn test_timestamp_serde_round_trip_is_a_plain_integer() {
        let timestamp = Timestamp::from_millis(1_700_000_000_123);

        let json = serde_json::to_string(&timestamp).unwrap();
        assert_eq!(json, "1700000000123");

        let recovered: Timestamp = serde_json::from_str(&json).unwrap();
        assert_eq!(recovered, timestamp);
        assert_eq!(recovered.as_millis(), 1_700_000_000_123);
    }

    /// Ordering is the ordering of the millisecond count, including the ends of
    /// the range, and it sorts the way the numbers do.
    #[test]
    fn test_timestamp_ordering_follows_the_millisecond_count() {
        let mut stamps = [
            Timestamp::from_millis(2),
            Timestamp::EPOCH,
            Timestamp::from_millis(u64::MAX),
            Timestamp::from_millis(1),
            Timestamp::from_millis(1_700_000_000_000),
        ];
        stamps.sort();

        assert_eq!(
            stamps.map(Timestamp::as_millis),
            [0, 1, 2, 1_700_000_000_000, u64::MAX]
        );
        assert!(Timestamp::from_millis(1) < Timestamp::from_millis(2));
        assert_eq!(
            Timestamp::from_millis(1_700_000_000_000),
            Timestamp::from_millis(1_700_000_000_000)
        );
        assert_eq!(Timestamp::EPOCH.as_millis(), 0);
    }
}
