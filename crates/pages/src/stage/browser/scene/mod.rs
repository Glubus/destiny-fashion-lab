pub(in crate::stage::browser) mod render;
pub(in crate::stage::browser) mod view;

use self::render::redraw;
use self::view::{ViewSlide, refit};
use crate::stage::browser::assets::{
    load_coop, load_dye_animations, load_effects, load_iridescence,
};
use crate::stage::browser::pose::apply_pose;
use crate::stage::browser::state::{
    CDN_CLIENT, COOP, DYE_ANIMATIONS, EFFECTS, IRIDESCENCE, PLAYBACK, POSE, RIGGING, Rigging,
    STATE, State, screen_quality, with_state,
};
use crate::stage::{Markers, StageStatus, touch::Pointers};
use dfl_types::pose::JointId;
use leptos::{
    prelude::*,
    task::spawn_local,
    wasm_bindgen::{JsCast, closure::Closure},
};
use viewer::{Rig, SLOTS, Scene};
use web_sys::HtmlCanvasElement;

/// Starts a scene on `canvas`, replacing the one of a previous page.
pub fn mount(canvas: HtmlCanvasElement, status: RwSignal<StageStatus>, markers: RwSignal<Markers>) {
    if STATE.with_borrow(|s| s.as_ref().is_some_and(|s| s.canvas == canvas)) {
        return;
    }
    let quality = screen_quality();
    match Scene::from_canvas(&canvas, quality) {
        Ok(scene) => {
            observe_size(&canvas);
            STATE.set(Some(State {
                scene,
                canvas,
                quality,
                wanted: [None; SLOTS],
                pointers: Pointers::default(),
                frame_pending: false,
                markers,
                status,
                weapon: None,
                slide: ViewSlide::rest(),
            }));
            apply_pose();
            if RIGGING.with_borrow(Option::is_none) {
                spawn_local(load_skeleton(status));
            }
            match IRIDESCENCE.with_borrow(Clone::clone) {
                Some(lookup) => with_state(|state| state.scene.set_iridescence_lookup(&lookup)),
                None => spawn_local(load_iridescence()),
            }
            match DYE_ANIMATIONS.with_borrow(Clone::clone) {
                Some(animations) => {
                    with_state(|state| state.scene.set_dye_animations(animations));
                }
                None => spawn_local(load_dye_animations()),
            }
            match COOP.with_borrow(Clone::clone) {
                Some(coop) => with_state(|state| state.scene.set_coop(coop)),
                None => spawn_local(load_coop()),
            }
            match EFFECTS.with_borrow(Clone::clone) {
                Some(effects) => with_state(|state| state.scene.set_effects(effects)),
                None => spawn_local(load_effects()),
            }
        }
        Err(error) => status.update(|s| s.error = Some(error.to_string())),
    }
}

/// Draws again whenever the canvas changes size: the window, or the
/// panels around it folding. The view refits to the picker at the new
/// size.
fn observe_size(canvas: &HtmlCanvasElement) {
    let resized = Closure::<dyn FnMut()>::new(move || {
        redraw();
        refit();
    });
    if let Ok(observer) = web_sys::ResizeObserver::new(resized.as_ref().unchecked_ref()) {
        observer.observe(canvas);
    }
    // The observer calls it for as long as the canvas lives.
    resized.forget();
}

/// Until the skeleton is in, and if it fails, the armor keeps the rest
/// pose it is modeled in.
async fn load_skeleton(status: RwSignal<StageStatus>) {
    let cdn = CDN_CLIENT.with(Clone::clone);
    match cdn.skeleton().await {
        Ok(skeleton) => {
            let markers = JointId::all()
                .into_iter()
                .map(|joint| skeleton.index(&joint.marker_bone()))
                .collect();
            let rig = POSE.with_borrow(|pose| Rig::new(&skeleton, pose));
            RIGGING.set(Some(Rigging {
                skeleton,
                markers,
                rig,
            }));
            apply_pose();
        }
        Err(error) => status.update(|s| s.error = Some(format!("Pose unavailable: {error}"))),
    }
}

/// The clock stops with the stage: its canvas is going away.
pub fn unmount() {
    PLAYBACK.with_borrow_mut(|playback| {
        playback.settle(js_sys::Date::now());
        playback.playing = false;
    });
}
