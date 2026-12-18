//! Values the app keeps in loco's shared store, made on first use.

use std::sync::{Arc, Mutex, PoisonError};

use loco_rs::app::AppContext;

/// The `T` in the shared store; `make` puts it there first when it is not.
/// Calls with one `install` wait for each other, so a value is made once
/// however many requests ask for it first. Tests may put their own value in
/// the store beforehand.
pub(crate) fn of<T: Send + Sync + 'static>(
    ctx: &AppContext,
    install: &Mutex<()>,
    make: impl FnOnce() -> T,
) -> Arc<T> {
    let _one_at_a_time = install.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(shared) = ctx.shared_store.get::<Arc<T>>() {
        return shared;
    }
    let shared = Arc::new(make());
    ctx.shared_store.insert(shared.clone());
    shared
}
