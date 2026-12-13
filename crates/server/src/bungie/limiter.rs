//! Limits what one account can ask of Bungie through the site's shared API
//! key: a request rate per account, and one outfit run at a time.
//!
//! In memory and per process, like the rest of the app's state. Memory is
//! bounded: an account whose allowance is full again is the same as an
//! account never seen, so it is dropped on a sweep.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use loco_rs::app::AppContext;

/// Requests an account may send at once, from a rested state.
const BURST: u32 = 20;
/// One more request per account is allowed every so often.
const REPLENISH: Duration = Duration::from_secs(1);
/// Sweeps the idle accounts at most this often.
const SWEEP_EVERY: Duration = Duration::from_secs(30);

/// Why a request is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Too many requests; the next one is allowed after this long.
    RateLimited { retry_after: Duration },
    /// An outfit run of this account is still going.
    Applying,
}

/// An account's allowance: `tokens` requests left as of `at`.
struct Allowance {
    tokens: f64,
    at: Instant,
}

struct State {
    allowances: HashMap<i64, Allowance>,
    applying: HashSet<i64>,
    swept_at: Instant,
}

/// The limits of every account; one per app, see [`Limiter::of`].
pub struct Limiter {
    burst: u32,
    replenish: Duration,
    state: Mutex<State>,
}

impl Limiter {
    /// `burst` requests at once, then one more every `replenish`.
    #[must_use]
    pub fn new(burst: u32, replenish: Duration) -> Self {
        Self {
            burst,
            replenish,
            state: Mutex::new(State {
                allowances: HashMap::new(),
                applying: HashSet::new(),
                swept_at: Instant::now(),
            }),
        }
    }

    /// The limiter of the app, made on first use in its shared store.
    /// Tests may put their own in the store beforehand.
    #[must_use]
    pub fn of(ctx: &AppContext) -> Arc<Self> {
        static INSTALL: Mutex<()> = Mutex::new(());
        let _one_at_a_time = INSTALL.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(limiter) = ctx.shared_store.get::<Arc<Self>>() {
            return limiter;
        }
        let limiter = Arc::new(Self::new(BURST, REPLENISH));
        ctx.shared_store.insert(limiter.clone());
        limiter
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // The state is a plain map: a panic elsewhere leaves it usable.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Spends one request of `account`'s allowance.
    ///
    /// # Errors
    /// [`Refusal::RateLimited`] when the allowance is spent.
    pub fn hit(&self, account: i64) -> Result<(), Refusal> {
        self.hit_at(account, Instant::now())
    }

    fn hit_at(&self, account: i64, now: Instant) -> Result<(), Refusal> {
        let mut state = self.lock();
        if now.saturating_duration_since(state.swept_at) >= SWEEP_EVERY {
            self.sweep(&mut state, now);
        }
        let burst = f64::from(self.burst);
        let allowance = state.allowances.entry(account).or_insert(Allowance {
            tokens: burst,
            at: now,
        });
        let elapsed = now.saturating_duration_since(allowance.at);
        allowance.tokens =
            (allowance.tokens + elapsed.as_secs_f64() / self.replenish.as_secs_f64()).min(burst);
        allowance.at = now;
        if allowance.tokens >= 1.0 {
            allowance.tokens -= 1.0;
            return Ok(());
        }
        let missing = 1.0 - allowance.tokens;
        Err(Refusal::RateLimited {
            retry_after: self.replenish.mul_f64(missing),
        })
    }

    /// Drops the accounts whose allowance is full again.
    fn sweep(&self, state: &mut State, now: Instant) {
        let rested = self.replenish.saturating_mul(self.burst);
        state
            .allowances
            .retain(|_, allowance| now.saturating_duration_since(allowance.at) < rested);
        state.swept_at = now;
    }

    /// Claims the one outfit run `account` may have going. The claim ends
    /// when the returned guard is dropped.
    ///
    /// # Errors
    /// [`Refusal::Applying`] while a run of the account holds the claim.
    pub fn begin_apply(self: &Arc<Self>, account: i64) -> Result<ApplyGuard, Refusal> {
        if self.lock().applying.insert(account) {
            Ok(ApplyGuard {
                limiter: self.clone(),
                account,
            })
        } else {
            Err(Refusal::Applying)
        }
    }

    /// Accounts holding something now, for the tests.
    #[cfg(test)]
    fn tracked(&self) -> usize {
        let state = self.lock();
        state.allowances.len() + state.applying.len()
    }
}

/// An account's outfit run in flight. Dropping it, whichever way the run
/// ended, lets the account start another.
#[must_use = "the claim ends when the guard is dropped"]
pub struct ApplyGuard {
    limiter: Arc<Limiter>,
    account: i64,
}

impl Drop for ApplyGuard {
    fn drop(&mut self) {
        self.limiter.lock().applying.remove(&self.account);
    }
}

impl std::fmt::Debug for ApplyGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApplyGuard")
            .field("account", &self.account)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn refuses_after_the_burst_and_lets_requests_through_as_it_replenishes() {
        let limiter = Limiter::new(3, SECOND);
        let start = Instant::now();
        for _ in 0..3 {
            assert_eq!(limiter.hit_at(1, start), Ok(()));
        }
        assert_eq!(
            limiter.hit_at(1, start),
            Err(Refusal::RateLimited {
                retry_after: SECOND
            })
        );
        // Half a second later a request is still half short.
        let Err(Refusal::RateLimited { retry_after }) = limiter.hit_at(1, start + SECOND / 2)
        else {
            panic!("refused");
        };
        assert!(retry_after <= SECOND / 2 + Duration::from_millis(1));
        assert_eq!(limiter.hit_at(1, start + SECOND), Ok(()));
        assert!(limiter.hit_at(1, start + SECOND).is_err());
    }

    #[test]
    fn accounts_do_not_share_an_allowance() {
        let limiter = Limiter::new(1, SECOND * 60);
        let start = Instant::now();
        assert_eq!(limiter.hit_at(1, start), Ok(()));
        assert!(limiter.hit_at(1, start).is_err());
        assert_eq!(limiter.hit_at(2, start), Ok(()));
    }

    #[test]
    fn a_rested_allowance_never_exceeds_the_burst() {
        let limiter = Limiter::new(2, SECOND);
        let start = Instant::now();
        let later = start + SECOND * 3600;
        assert_eq!(limiter.hit_at(1, start), Ok(()));
        assert_eq!(limiter.hit_at(1, later), Ok(()));
        assert_eq!(limiter.hit_at(1, later), Ok(()));
        assert!(limiter.hit_at(1, later).is_err());
    }

    #[test]
    fn forgets_idle_accounts() {
        let limiter = Limiter::new(2, SECOND);
        let start = Instant::now();
        for account in 0..100 {
            assert_eq!(limiter.hit_at(account, start), Ok(()));
        }
        assert_eq!(limiter.tracked(), 100);
        // Past the sweep interval and the time to rest: only the caller stays.
        assert_eq!(
            limiter.hit_at(1000, start + SWEEP_EVERY + SECOND * 5),
            Ok(())
        );
        assert_eq!(limiter.tracked(), 1);
    }

    #[test]
    fn sweeping_keeps_an_account_still_short_of_requests() {
        let limiter = Limiter::new(2, SWEEP_EVERY * 4);
        let start = Instant::now();
        assert_eq!(limiter.hit_at(1, start), Ok(()));
        assert_eq!(limiter.hit_at(1, start), Ok(()));
        let later = start + SWEEP_EVERY;
        assert_eq!(limiter.hit_at(2, later), Ok(()));
        assert_eq!(limiter.tracked(), 2);
        assert!(limiter.hit_at(1, later).is_err());
    }

    #[test]
    fn one_apply_per_account_until_the_guard_drops() {
        let limiter = Arc::new(Limiter::new(1, SECOND));
        let first = limiter.begin_apply(1).expect("first run");
        assert_eq!(limiter.begin_apply(1).err(), Some(Refusal::Applying));
        assert!(limiter.begin_apply(2).is_ok());
        drop(first);
        // Each of those guards was dropped at once: nothing stays claimed.
        assert!(limiter.begin_apply(1).is_ok());
        assert_eq!(limiter.tracked(), 0);
    }
}
