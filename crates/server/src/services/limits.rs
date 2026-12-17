//! What an account may create: how fast, and how many it keeps. One per app,
//! in the shared store, so that the REST route and the server function spend
//! the same allowance.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use loco_rs::app::AppContext;

use crate::settings::{OutfitRate, Settings};

/// Accounts the limiter remembers before it forgets the ones that have fully
/// recovered.
const LIMITER_PRUNE_AT: usize = 10_000;

#[derive(Debug)]
pub struct CreateLimits {
    replenish: Duration,
    burst: u32,
    pub(crate) max_per_account: u64,
    /// By account: when the account's allowance is whole again.
    full_at: Mutex<HashMap<i64, Instant>>,
}

impl CreateLimits {
    fn new(rate: &OutfitRate) -> Self {
        Self {
            replenish: Duration::from_secs(rate.replenish_seconds),
            burst: rate.burst,
            max_per_account: rate.max_per_account,
            full_at: Mutex::default(),
        }
    }

    /// Spends one creation of `account`: a burst of `burst`, then one more
    /// every `replenish`. When there is none left, how long until there is.
    pub(crate) fn take(&self, account: i64) -> Result<(), Duration> {
        self.take_at(account, Instant::now())
    }

    fn take_at(&self, account: i64, now: Instant) -> Result<(), Duration> {
        let mut full_at = self.full_at.lock().unwrap_or_else(PoisonError::into_inner);
        let spent_until = full_at
            .get(&account)
            .copied()
            .filter(|at| *at > now)
            .unwrap_or(now)
            + self.replenish;
        let ahead = spent_until.saturating_duration_since(now);
        let allowed = self.replenish * self.burst;
        if ahead > allowed {
            return Err(ahead - allowed);
        }
        if full_at.len() >= LIMITER_PRUNE_AT {
            full_at.retain(|_, at| *at > now);
        }
        full_at.insert(account, spent_until);
        Ok(())
    }
}

/// The comments an account may write: the same `burst` and
/// `replenish_seconds` as creations, spent from an allowance of their own,
/// so that writing a comment does not cost an outfit (and the other way
/// round).
#[derive(Debug)]
pub struct CommentLimits {
    inner: CreateLimits,
}

impl CommentLimits {
    /// Spends one comment of `account`. When there is none left, how long
    /// until there is.
    pub(crate) fn take(&self, account: i64) -> Result<(), Duration> {
        self.inner.take(account)
    }
}

/// The comment limits, made on first use in the app's shared store.
///
/// # Panics
/// When `settings.outfit_rate` is missing or has a zero pace.
#[must_use]
pub fn comments(ctx: &AppContext) -> Arc<CommentLimits> {
    static INSTALL: Mutex<()> = Mutex::new(());
    let _one_at_a_time = INSTALL.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(limits) = ctx.shared_store.get::<Arc<CommentLimits>>() {
        return limits;
    }
    let settings: Settings = ctx
        .config
        .settings()
        .expect("config needs a valid `settings:` block (see Settings)");
    let rate = settings.outfit_rate;
    assert!(
        rate.replenish_seconds > 0 && rate.burst > 0,
        "settings.outfit_rate: replenish_seconds and burst must be > 0"
    );
    let limits = Arc::new(CommentLimits {
        inner: CreateLimits::new(&rate),
    });
    ctx.shared_store.insert(limits.clone());
    limits
}

/// The limits of the app, made on first use in its shared store from
/// `settings.outfit_rate`.
///
/// # Panics
/// When `settings.outfit_rate` is missing or has a zero limit.
#[must_use]
pub fn of(ctx: &AppContext) -> Arc<CreateLimits> {
    static INSTALL: Mutex<()> = Mutex::new(());
    let _one_at_a_time = INSTALL.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(limits) = ctx.shared_store.get::<Arc<CreateLimits>>() {
        return limits;
    }
    let settings: Settings = ctx
        .config
        .settings()
        .expect("config needs a valid `settings:` block (see Settings)");
    let rate = settings.outfit_rate;
    assert!(
        rate.replenish_seconds > 0 && rate.burst > 0 && rate.max_per_account > 0,
        "settings.outfit_rate: replenish_seconds, burst and max_per_account must be > 0"
    );
    let limits = Arc::new(CreateLimits::new(&rate));
    ctx.shared_store.insert(limits.clone());
    limits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits(burst: u32) -> CreateLimits {
        CreateLimits::new(&OutfitRate {
            replenish_seconds: 10,
            burst,
            max_per_account: 5,
        })
    }

    #[test]
    fn an_account_gets_a_burst_then_one_creation_per_interval() {
        let limits = limits(3);
        let start = Instant::now();
        for _ in 0..3 {
            assert_eq!(limits.take_at(1, start), Ok(()));
        }
        assert_eq!(limits.take_at(1, start), Err(Duration::from_secs(10)));
        // Others are not held up by it.
        assert_eq!(limits.take_at(2, start), Ok(()));
        // One interval gives one more, and no more.
        let later = start + Duration::from_secs(10);
        assert_eq!(limits.take_at(1, later), Ok(()));
        assert_eq!(limits.take_at(1, later), Err(Duration::from_secs(10)));
        // A long rest gives back the burst, not more.
        let rested = start + Duration::from_secs(10_000);
        for _ in 0..3 {
            assert_eq!(limits.take_at(1, rested), Ok(()));
        }
        assert!(limits.take_at(1, rested).is_err());
    }
}
