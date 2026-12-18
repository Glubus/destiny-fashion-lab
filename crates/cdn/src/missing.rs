use std::{
    collections::{HashSet, VecDeque},
    time::{Duration, Instant},
};

/// Paths Bungie answered 404 to, oldest first. Every entry lives the same
/// time, so the insertion order is the expiry order.
#[derive(Debug)]
pub(crate) struct Missing {
    ttl: Duration,
    capacity: usize,
    order: VecDeque<(Instant, String)>,
    keys: HashSet<String>,
}

impl Missing {
    pub(crate) fn new(ttl: Duration, capacity: usize) -> Self {
        Self {
            ttl,
            capacity,
            order: VecDeque::new(),
            keys: HashSet::new(),
        }
    }

    fn forget_oldest(&mut self) {
        if let Some((_, key)) = self.order.pop_front() {
            self.keys.remove(&key);
        }
    }

    fn expire(&mut self, now: Instant) {
        while self
            .order
            .front()
            .is_some_and(|(at, _)| now.duration_since(*at) >= self.ttl)
        {
            self.forget_oldest();
        }
    }

    pub(crate) fn contains(&mut self, key: &str, now: Instant) -> bool {
        self.expire(now);
        self.keys.contains(key)
    }

    /// Remembers `key`; at capacity, the oldest entry makes room.
    pub(crate) fn insert(&mut self, key: String, now: Instant) {
        self.expire(now);
        if self.capacity == 0 || self.keys.contains(&key) {
            return;
        }
        while self.order.len() >= self.capacity {
            self.forget_oldest();
        }
        self.keys.insert(key.clone());
        self.order.push_back((now, key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forgets_missing_paths_after_their_time_and_the_oldest_past_the_capacity() {
        let start = Instant::now();
        let mut missing = Missing::new(Duration::from_secs(10), 2);
        missing.insert("a".into(), start);
        missing.insert("b".into(), start + Duration::from_secs(1));
        assert!(missing.contains("a", start + Duration::from_secs(9)));

        // A third entry pushes the oldest out.
        missing.insert("c".into(), start + Duration::from_secs(2));
        assert!(!missing.contains("a", start + Duration::from_secs(3)));
        assert!(missing.contains("b", start + Duration::from_secs(3)));
        assert_eq!(missing.order.len(), 2);

        // Each entry expires on its own clock.
        assert!(!missing.contains("b", start + Duration::from_secs(11)));
        assert!(missing.contains("c", start + Duration::from_secs(11)));
        assert!(!missing.contains("c", start + Duration::from_secs(12)));
        assert!(missing.keys.is_empty() && missing.order.is_empty());
    }
}
