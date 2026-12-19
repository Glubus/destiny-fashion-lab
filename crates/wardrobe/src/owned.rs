//! What an account owns of the catalog, read from its Bungie profile.
//!
//! Three sources say it, and none says it all: item instances (what the
//! character wears, carries or stores), the plug sets (shaders and
//! ornaments are unlocked, not held as items) and the collectibles
//! (everything ever acquired, even when the instance is gone). Their union
//! is mapped onto the catalog and widened to every item with the same look,
//! so the representative the catalog shows for a look matches.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use loco_rs::prelude::*;

use crate::Error;
use bungie::{Client, Holdings, Withheld};
use dfl_types::game::Game;

/// How long an account's answer is reused.
pub const CACHE_LIFETIME: Duration = Duration::from_secs(5 * 60);

/// The profile components read at once: vault, inventories, equipment,
/// plug sets (they come with 305) and collectibles. About 1.8 MB for an
/// account with thousands of items.
const COMPONENTS: &str = "102,201,205,305,800";

/// Whether the answer could be computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ready,
    /// Bungie withholds the vault and inventories: the application lacks the
    /// scope "Read your Destiny 2 vault and inventory".
    NeedsInventoryScope,
    /// Bungie did not answer or switched the components off.
    Unavailable,
}

/// The catalog items an account can use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owned {
    pub status: Status,
    /// Catalog hashes, sorted.
    pub hashes: Vec<u32>,
}

impl Owned {
    const fn without(status: Status) -> Self {
        Self {
            status,
            hashes: Vec::new(),
        }
    }
}

/// The answers computed lately, by account, in the app's shared store.
#[derive(Default)]
struct Cache {
    entries: Mutex<HashMap<i64, (Instant, Arc<Owned>)>>,
    /// One turn at a time for each account to read its profile: a page of
    /// requests made together (a random look) would else each read the
    /// 1.8 MB profile at once, and Bungie refuses some of them.
    flights: Mutex<HashMap<i64, Arc<tokio::sync::Mutex<()>>>>,
}

impl Cache {
    fn of(ctx: &AppContext) -> Arc<Self> {
        if let Some(cache) = ctx.shared_store.get::<Arc<Self>>() {
            return cache;
        }
        let cache = Arc::new(Self::default());
        ctx.shared_store.insert(cache.clone());
        cache
    }

    fn flight(&self, account: i64) -> Option<Arc<tokio::sync::Mutex<()>>> {
        let mut flights = self.flights.lock().ok()?;
        Some(flights.entry(account).or_default().clone())
    }

    fn fresh(&self, account: i64) -> Option<Arc<Owned>> {
        let entries = self.entries.lock().ok()?;
        let (at, owned) = entries.get(&account)?;
        (at.elapsed() < CACHE_LIFETIME).then(|| owned.clone())
    }

    fn forget(&self, account: i64) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.remove(&account);
        }
    }

    fn keep(&self, account: i64, owned: Arc<Owned>) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.retain(|_, (at, _)| at.elapsed() < CACHE_LIFETIME);
            entries.insert(account, (Instant::now(), owned));
        }
    }
}

/// The columns of a catalog row that map holdings onto it.
type Row = (i64, Option<i64>, String);

/// Every catalog hash the holdings give, and the hashes that share a look
/// with one of them. `rows` are `(hash, collectible_hash, look_key)`.
fn expand(rows: &[Row], holdings: &Holdings) -> Vec<u32> {
    let items: HashSet<i64> = holdings.items.iter().map(|&h| i64::from(h)).collect();
    let collectibles: HashSet<i64> = holdings
        .collectibles
        .iter()
        .map(|&h| i64::from(h))
        .collect();
    let owned = |(hash, collectible, _): &Row| {
        items.contains(hash) || collectible.is_some_and(|c| collectibles.contains(&c))
    };
    let looks: HashSet<&str> = rows
        .iter()
        .filter(|row| owned(row))
        .map(|(_, _, look)| look.as_str())
        .filter(|look| !look.is_empty())
        .collect();
    let mut hashes: Vec<u32> = rows
        .iter()
        .filter(|row| owned(row) || looks.contains(row.2.as_str()))
        .filter_map(|(hash, _, _)| u32::try_from(*hash).ok())
        .collect();
    hashes.sort_unstable();
    hashes
}

impl Owned {
    /// The catalog hashes `holdings` give.
    ///
    /// # Errors
    /// Database errors.
    pub async fn from_holdings(
        db: &DatabaseConnection,
        holdings: &Holdings,
    ) -> Result<Self, Error> {
        let rows: Vec<Row> = queries::items::looks(db, Game::Destiny2.as_str()).await?;
        Ok(Self {
            status: Status::Ready,
            hashes: expand(&rows, holdings),
        })
    }

    /// What `account` owns: the cached answer unless `refresh` asks for a
    /// new one or it is older than [`CACHE_LIFETIME`]. Only a ready answer
    /// is kept, so that a Bungie hiccup does not stick for five minutes.
    ///
    /// # Errors
    /// Database errors. Bungie's failures are a [`Status`], not an error.
    pub async fn of_account(
        ctx: &AppContext,
        client: &Client,
        access_token: &str,
        account: i64,
        membership: Option<(i32, &str)>,
        refresh: bool,
    ) -> Result<Arc<Self>, Error> {
        let cache = Cache::of(ctx);
        if !refresh && let Some(owned) = cache.fresh(account) {
            return Ok(owned);
        }
        let flight = cache.flight(account);
        let _turn = match &flight {
            Some(flight) => Some(flight.lock().await),
            None => None,
        };
        // A request that waited for its turn finds the answer of the one before.
        if !refresh && let Some(owned) = cache.fresh(account) {
            return Ok(owned);
        }
        let Some(membership) = membership else {
            return Ok(Arc::new(Self {
                status: Status::Ready,
                hashes: Vec::new(),
            }));
        };
        let profile = match client.profile(access_token, membership, COMPONENTS).await {
            Ok(profile) => profile,
            Err(err) if err.is_missing_scope() => {
                cache.forget(account);
                return Ok(Arc::new(Self::without(Status::NeedsInventoryScope)));
            }
            Err(err) => {
                tracing::warn!(%err, "reading the profile of an account for what it owns");
                cache.forget(account);
                return Ok(Arc::new(Self::without(Status::Unavailable)));
            }
        };
        let owned = match profile.holdings() {
            Ok(holdings) => Self::from_holdings(&ctx.db, &holdings).await?,
            Err(Withheld::MissingScope) => Self::without(Status::NeedsInventoryScope),
            Err(Withheld::Disabled) => Self::without(Status::Unavailable),
        };
        let owned = Arc::new(owned);
        if owned.status == Status::Ready {
            cache.keep(account, owned.clone());
        } else {
            cache.forget(account);
        }
        Ok(owned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(hash: i64, collectible: Option<i64>, look: &str) -> Row {
        (hash, collectible, look.to_owned())
    }

    #[test]
    fn unions_the_sources_and_widens_to_the_whole_look() {
        let rows = [
            row(1, Some(901), "helm"),
            row(2, None, "helm"),
            row(3, Some(903), "shader"),
            row(4, None, "plug"),
            row(5, Some(905), "other"),
            row(6, None, "other"),
            row(7, None, ""),
            row(8, None, ""),
        ];
        let holdings = Holdings {
            // An instance of 1's reissue; an unlocked plug; an unknown hash.
            items: vec![2, 4, 7, 777],
            collectibles: vec![903, 999],
        };
        // 2 widens to 1; 4 is a plug; 3 comes from its collectible; 7 has no
        // look to widen; 5 and 6 are not owned.
        assert_eq!(expand(&rows, &holdings), [1, 2, 3, 4, 7]);
    }

    #[test]
    fn a_collectible_widens_too() {
        let rows = [row(1, Some(901), "helm"), row(2, None, "helm")];
        let holdings = Holdings {
            items: Vec::new(),
            collectibles: vec![901],
        };
        assert_eq!(expand(&rows, &holdings), [1, 2]);
    }
}
