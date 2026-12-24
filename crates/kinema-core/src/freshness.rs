//! When a saved catalog feed is old enough to refresh by itself.
//!
//! Feeds (Browse pages and Discover rows) and the unfinished shows of My Kinema
//! have a deadline. Other details, seasons and stream sources refresh only when
//! the user asks.

const HOUR: u64 = 60 * 60;

/// A failed automatic refresh is not repeated for this long.
pub const RETRY_AFTER_SECS: u64 = HOUR;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FeedKind {
    /// What is trending this week.
    Trending,
    /// A page of the Browse grid, with or without filters.
    Catalog,
    /// Recent releases of one genre.
    NewInGenre,
    /// Titles recommended for one title.
    Recommendations,
    /// Details and current season of a show the user is watching.
    FollowedShow,
}

impl FeedKind {
    pub const fn max_age_secs(self) -> u64 {
        match self {
            Self::Trending => 12 * HOUR,
            Self::Catalog | Self::NewInGenre | Self::FollowedShow => 24 * HOUR,
            Self::Recommendations => 7 * 24 * HOUR,
        }
    }
}

/// Fetch history of one saved feed, in Unix seconds.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FeedHistory {
    /// The last successful fetch.
    pub fetched_at: Option<u64>,
    /// The last attempt, only when it failed.
    pub failed_at: Option<u64>,
}

/// Whether showing the feed at `now` should fetch it again. A time in the
/// future means the clock moved back, so it proves nothing: the feed is due.
pub fn is_due(kind: FeedKind, history: FeedHistory, now: u64) -> bool {
    let within = |time: Option<u64>, limit| {
        time.and_then(|time| now.checked_sub(time))
            .is_some_and(|age| age < limit)
    };
    !within(history.fetched_at, kind.max_age_secs()) && !within(history.failed_at, RETRY_AFTER_SECS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn history(fetched_ago: Option<u64>, failed_ago: Option<u64>) -> FeedHistory {
        FeedHistory {
            fetched_at: fetched_ago.map(|ago| NOW - ago),
            failed_at: failed_ago.map(|ago| NOW - ago),
        }
    }

    #[test]
    fn each_feed_is_due_exactly_at_its_deadline() {
        for (kind, hours) in [
            (FeedKind::Trending, 12),
            (FeedKind::Catalog, 24),
            (FeedKind::NewInGenre, 24),
            (FeedKind::Recommendations, 168),
            (FeedKind::FollowedShow, 24),
        ] {
            assert!(!is_due(kind, history(Some(hours * HOUR - 1), None), NOW));
            assert!(is_due(kind, history(Some(hours * HOUR), None), NOW));
        }
        assert!(is_due(FeedKind::Trending, history(None, None), NOW));
    }

    #[test]
    fn a_failure_waits_before_the_next_automatic_attempt() {
        let old = Some(48 * HOUR);
        assert!(!is_due(FeedKind::Catalog, history(old, Some(60)), NOW));
        assert!(is_due(FeedKind::Catalog, history(old, Some(HOUR)), NOW));
        // Never fetched: the wait applies as well.
        assert!(!is_due(FeedKind::Catalog, history(None, Some(60)), NOW));
    }

    #[test]
    fn times_in_the_future_do_not_freeze_a_feed() {
        let future = FeedHistory {
            fetched_at: Some(NOW + 1),
            failed_at: Some(NOW + 1),
        };
        assert!(is_due(FeedKind::Catalog, future, NOW));
    }
}
