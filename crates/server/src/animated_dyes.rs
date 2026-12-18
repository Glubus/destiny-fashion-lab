//! The animated dyes of the app: the table under the site root, read on
//! first use into the app's shared store.

use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use cdn::AnimatedDyes;
use loco_rs::app::AppContext;

use crate::{settings::Settings, shared};

/// The table of the app, read on first use. Tests may put their own in
/// the store beforehand.
///
/// # Panics
/// When the `settings:` block is invalid (checked at boot).
#[must_use]
pub fn of(ctx: &AppContext) -> Arc<AnimatedDyes> {
    static INSTALL: Mutex<()> = Mutex::new(());
    shared::of(ctx, &INSTALL, || {
        let settings = Settings::checked(ctx);
        AnimatedDyes::read(&Path::new(&settings.site.root).join(cdn::ANIMATED_DYES_FILE))
    })
}
