pub(in crate::stage::browser) mod cdn;
pub(in crate::stage::browser) mod items;

use self::items::cached;
use crate::stage::browser::scene::render::redraw;
use crate::stage::browser::state::{COOP, DYE_ANIMATIONS, EFFECTS, IRIDESCENCE, with_state};
use std::rc::Rc;

/// Where the site may put an iridescence lookup (a row per iridescence
/// id, 128 rows); without one, iridescent dyes are drawn as plain ones.
const IRIDESCENCE_PATH: &str = "/pkg/iridescence-lookup.png";

/// The site file at `path` (from the origin), if the site has it.
async fn site_file(path: &str) -> Option<impl std::ops::Deref<Target = [u8]>> {
    let origin = web_sys::window()
        .and_then(|w| w.location().origin().ok())
        .unwrap_or_default();
    let response = reqwest::get(format!("{origin}{path}")).await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    response.bytes().await.ok()
}

/// Fetches the iridescence lookup, if the site has one, and gives it to
/// the scene.
pub(in crate::stage::browser) async fn load_iridescence() {
    let Some(bytes) = site_file(IRIDESCENCE_PATH).await else {
        return;
    };
    let Ok(lookup) = viewer::Image::decode(&bytes) else {
        return;
    };
    let lookup = Rc::new(lookup);
    IRIDESCENCE.set(Some(lookup.clone()));
    with_state(|state| state.scene.set_iridescence_lookup(&lookup));
    redraw();
}

/// Where the site may put the animated dyes' programs (see
/// `tgx::DyeAnimations`); without them, dyes keep the gear files'
/// frozen frame.
const DYE_ANIMATIONS_PATH: &str = "/pkg/dye-animations.bin";

/// Fetches the animated dyes' programs, if the site has them, and gives
/// them to the scene.
pub(in crate::stage::browser) async fn load_dye_animations() {
    let Some(bytes) = site_file(DYE_ANIMATIONS_PATH).await else {
        return;
    };
    let Ok(animations) = viewer::DyeAnimations::parse(&bytes) else {
        return;
    };
    DYE_ANIMATIONS.set(Some(animations.clone()));
    with_state(|state| state.scene.set_dye_animations(animations));
    redraw();
}

/// Where the site may put the cross-item rules (see `tgx::CoopTable`);
/// without them, every part shows whatever else is equipped.
const COOP_PATH: &str = "/pkg/coop.bin";

/// Fetches the cross-item rules, if the site has them, and gives them
/// to the scene.
pub(in crate::stage::browser) async fn load_coop() {
    let Some(bytes) = site_file(COOP_PATH).await else {
        return;
    };
    let Ok(coop) = viewer::CoopTable::parse(&bytes) else {
        return;
    };
    COOP.set(Some(coop.clone()));
    with_state(|state| state.scene.set_coop(coop));
    redraw();
}

/// Where the site may put the game's own materials (see
/// `tgx::EffectTable`); without them, gear keeps the ported materials.
const EFFECTS_PATH: &str = "/pkg/effects.bin";

/// Fetches the game's own materials, if the site has them, gives them
/// to the scene and puts the items already shown back in their slots
/// to draw with them.
pub(in crate::stage::browser) async fn load_effects() {
    let Some(bytes) = site_file(EFFECTS_PATH).await else {
        return;
    };
    let Ok(effects) = viewer::EffectTable::parse(&bytes) else {
        return;
    };
    let effects = Rc::new(effects);
    EFFECTS.set(Some(effects.clone()));
    with_state(|state| {
        state.scene.set_effects(effects);
        for (index, want) in state.wanted.into_iter().enumerate() {
            if let Some((model, shader)) = want.and_then(cached) {
                state.scene.set_slot(index, Some(&model), shader.as_deref());
            }
        }
        if let Some((weapon, shader)) = state.weapon.and_then(cached) {
            state.scene.set_weapon(Some(&weapon), shader.as_deref());
        }
    });
    redraw();
}
