//! The animated dyes of the app: the table under the site root, read on
//! first use into the app's shared store.

use std::{
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

use cdn::AnimatedDyes;
use loco_rs::app::AppContext;

use crate::settings::Settings;

/// The table of the app, read on first use. Tests may put their own in
/// the store beforehand.
///
/// # Panics
/// When the `settings:` block is invalid (checked at boot).
#[must_use]
pub fn of(ctx: &AppContext) -> Arc<AnimatedDyes> {
    static INSTALL: Mutex<()> = Mutex::new(());
    let _one_at_a_time = INSTALL.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(dyes) = ctx.shared_store.get::<Arc<AnimatedDyes>>() {
        return dyes;
    }
    let settings: Settings = ctx
        .config
        .settings()
        .expect("config needs a valid `settings:` block (see Settings)");
    let dyes = Arc::new(AnimatedDyes::read(
        &Path::new(&settings.site.root).join(cdn::ANIMATED_DYES_FILE),
    ));
    ctx.shared_store.insert(dyes.clone());
    dyes
}
