//! Who looked at which outfit lately, so that a view counts once per visitor.

use std::{
    collections::HashMap,
    hash::{BuildHasher, RandomState},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

/// How long a visit counts once: a visitor adds at most one view to an
/// outfit per window.
const VIEW_WINDOW: Duration = Duration::from_secs(3600);
/// Most (visitor, outfit) pairs a [`ViewLedger`] remembers.
const VIEW_LEDGER_CAP: usize = 50_000;

/// Who looked at which outfit lately, so that a visitor adds at most one
/// view to an outfit per hour and looping on a page cannot pump `popular`.
/// Lives in memory (a restart forgets, which only allows one more view) and
/// is bounded: when it is full of pairs still inside their hour, further
/// visitors count nothing until some expire.
#[derive(Debug, Default)]
pub struct ViewLedger {
    seen: Mutex<HashMap<(u64, i64), Instant>>,
    /// Keyed per process: visitors are remembered as hashes of who they
    /// are, never as the IPs or ids themselves.
    hasher: RandomState,
}

impl ViewLedger {
    /// Whether a visit of `visitor` (any stable description of them: an
    /// account, an IP) to the outfit with this `outfit` id is a new view,
    /// which it then counts as seen.
    #[must_use]
    pub fn admit(&self, visitor: &str, outfit: i64) -> bool {
        self.admit_at(visitor, outfit, Instant::now())
    }

    fn admit_at(&self, visitor: &str, outfit: i64, now: Instant) -> bool {
        let key = (self.hasher.hash_one(visitor), outfit);
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        if seen
            .get(&key)
            .is_some_and(|at| now.saturating_duration_since(*at) < VIEW_WINDOW)
        {
            return false;
        }
        if seen.len() >= VIEW_LEDGER_CAP && !seen.contains_key(&key) {
            seen.retain(|_, at| now.saturating_duration_since(*at) < VIEW_WINDOW);
            if seen.len() >= VIEW_LEDGER_CAP {
                return false;
            }
        }
        seen.insert(key, now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_visitor_adds_one_view_per_outfit_and_hour() {
        let ledger = ViewLedger::default();
        let start = Instant::now();
        assert!(ledger.admit_at("account:1", 7, start));
        // Looping on the page, or on another outfit, or as someone else.
        assert!(!ledger.admit_at("account:1", 7, start + Duration::from_secs(1)));
        assert!(!ledger.admit_at("account:1", 7, start + VIEW_WINDOW - Duration::from_secs(1)));
        assert!(ledger.admit_at("account:1", 8, start));
        assert!(ledger.admit_at("account:2", 7, start));
        // The hour is over: the next visit is a new view.
        assert!(ledger.admit_at("account:1", 7, start + VIEW_WINDOW));
    }

    #[test]
    fn a_full_ledger_forgets_the_expired_and_counts_nothing_else() {
        let ledger = ViewLedger::default();
        let start = Instant::now();
        for outfit in 0..VIEW_LEDGER_CAP as i64 {
            assert!(ledger.admit_at("a", outfit, start));
        }
        // Everything is still inside its hour: nothing new is remembered.
        let soon = start + Duration::from_secs(60);
        assert!(!ledger.admit_at("b", 0, soon));
        assert!(!ledger.admit_at("a", 0, soon));
        // Once the hour is over the table makes room again.
        assert!(ledger.admit_at("b", 0, start + VIEW_WINDOW));
    }
}
