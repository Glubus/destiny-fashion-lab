//! The app's one limiter of what accounts ask of Bungie.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use bungie::limiter::Limiter;
use loco_rs::app::AppContext;

use crate::shared;

/// Requests an account may send at once, from a rested state.
const BURST: u32 = 20;
/// One more request per account is allowed every so often.
const REPLENISH: Duration = Duration::from_secs(1);

/// The limiter of the app, made on first use in its shared store.
/// Tests may put their own in the store beforehand.
#[must_use]
pub fn of(ctx: &AppContext) -> Arc<Limiter> {
    static INSTALL: Mutex<()> = Mutex::new(());
    shared::of(ctx, &INSTALL, || Limiter::new(BURST, REPLENISH))
}
