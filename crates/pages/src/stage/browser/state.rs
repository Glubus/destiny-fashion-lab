use crate::stage::browser::assets::cdn::cdn_base;
use crate::stage::browser::assets::items::Want;
use crate::stage::browser::scene::view::ViewSlide;
use crate::stage::{Markers, StageStatus, touch::Pointers};
use dfl_types::game::ItemId;
use dfl_types::outfit::{Body, Label};
use dfl_types::{motion::Animation, pose::JointId};
use leptos::prelude::*;
use state::outfit::Editor;
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use viewer::{Cdn, Clip, LoadedItem, Pose, Quality, Rig, SLOTS, Scene, Skeleton};
use web_sys::HtmlCanvasElement;

/// Phones: a touch screen in a window as narrow as the phone layout
/// (the width of `glubus_ui::PHONE_QUERY`).
const PHONE_QUERY: &str = "(pointer: coarse) and (max-width: 760px)";

pub(in crate::stage::browser) struct State {
    pub(in crate::stage::browser) scene: Scene,
    pub(in crate::stage::browser) canvas: HtmlCanvasElement,
    /// How much the scene spends per frame, fixed with the scene.
    pub(in crate::stage::browser) quality: Quality,
    pub(in crate::stage::browser) wanted: [Option<Want>; SLOTS],
    /// What is touching the canvas.
    pub(in crate::stage::browser) pointers: Pointers,
    pub(in crate::stage::browser) frame_pending: bool,
    pub(in crate::stage::browser) markers: RwSignal<Markers>,
    /// Where a shader that fails to build is reported.
    pub(in crate::stage::browser) status: RwSignal<StageStatus>,
    /// The weapon asked for.
    pub(in crate::stage::browser) weapon: Option<Want>,
    /// The view sliding beside the open picker.
    pub(in crate::stage::browser) slide: ViewSlide,
}

/// A joint marker being dragged: `anchor` moves as the pointer does,
/// on the plane facing the camera, and `turn` says which joints turn
/// to follow it.
pub(in crate::stage::browser) struct JointDrag {
    pub(in crate::stage::browser) editor: Editor,
    /// The pointer that holds the marker: the others leave it alone.
    pub(in crate::stage::browser) pointer: i32,
    /// The pose when the drag started.
    pub(in crate::stage::browser) rig: Rig,
    pub(in crate::stage::browser) turn: Turn,
    /// The point that follows the pointer, where it was at the start.
    pub(in crate::stage::browser) anchor: [f32; 3],
    /// The point under the pointer at the start, on the plane through
    /// `anchor`.
    pub(in crate::stage::browser) grab: [f32; 3],
}

/// The joints a drag turns, with their skeleton bones and their angles
/// when the drag started.
pub(in crate::stage::browser) enum Turn {
    /// One joint, about `pivot`.
    One {
        joint: JointId,
        bone: usize,
        start: [f32; 3],
        pivot: [f32; 3],
    },
    /// A limb: upper and lower joints, and the bone at its end.
    Limb {
        joints: [JointId; 2],
        bones: [usize; 3],
        start: [[f32; 3]; 2],
    },
}

/// The skeleton and what the stage needs of it.
pub(in crate::stage::browser) struct Rigging {
    pub(in crate::stage::browser) skeleton: Skeleton,
    /// Skeleton index of each marker of `JointId::all()`.
    pub(in crate::stage::browser) markers: Vec<Option<usize>>,
    /// The pose shown.
    pub(in crate::stage::browser) rig: Rig,
}

/// The animation on the guardian, and where it stands.
#[derive(Default)]
pub(in crate::stage::browser) struct Playback {
    /// The animation asked for.
    pub(in crate::stage::browser) wanted: Option<Animation>,
    /// Its frames, once in.
    pub(in crate::stage::browser) clip: Option<Rc<Clip>>,
    /// The animation moves, as far as the editor goes (else it holds).
    pub(in crate::stage::browser) playing: bool,
    /// Seconds into the clip, as of `since`.
    pub(in crate::stage::browser) position: f32,
    /// `Date.now()` when `position` was last settled, in milliseconds.
    pub(in crate::stage::browser) since: f64,
}

impl Playback {
    /// The clip is on the guardian and its clock runs.
    pub(in crate::stage::browser) fn running(&self) -> bool {
        self.playing && self.clip.is_some()
    }

    /// Brings `position` up to `now`.
    pub(in crate::stage::browser) fn settle(&mut self, now: f64) {
        if let (true, Some(clip)) = (self.running(), &self.clip) {
            let elapsed = ((now - self.since) / 1000.0) as f32;
            self.position = (self.position + elapsed).rem_euclid(clip.duration());
        }
        self.since = now;
    }

    /// The frames shown: the animation's, once it is in.
    pub(in crate::stage::browser) fn clip(&self) -> Option<&Rc<Clip>> {
        self.wanted.and(self.clip.as_ref())
    }
}

/// A decoded item and its name.
type Cached = (Label, Rc<LoadedItem>);

type PendingLoad = futures_util::future::Shared<
    futures_util::future::LocalBoxFuture<'static, Result<Cached, String>>,
>;

thread_local! {
    pub(in crate::stage::browser) static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    /// Decoded items and their names, by game, hash and body; survives
    /// canvas remounts, and gives each new page's editor its labels.
    pub(in crate::stage::browser) static CACHE: RefCell<HashMap<(ItemId, Body), Cached>> = RefCell::new(HashMap::new());
    /// Item loads under way: slots asking for the same item (a shader
    /// on several pieces) share one request, download and decode.
    pub(in crate::stage::browser) static PENDING: RefCell<HashMap<(ItemId, Body), PendingLoad>> = RefCell::new(HashMap::new());
    pub(in crate::stage::browser) static CDN_CLIENT: Cdn = Cdn::server(&cdn_base());
    /// Once the skeleton is in; survives canvas remounts.
    pub(in crate::stage::browser) static RIGGING: RefCell<Option<Rigging>> = const { RefCell::new(None) };
    /// The pose the editor asks for, applied once the skeleton is in.
    pub(in crate::stage::browser) static POSE: RefCell<Pose> = RefCell::new(Pose::default());
    /// Animations decoded so far, by id.
    pub(in crate::stage::browser) static CLIPS: RefCell<HashMap<&'static str, Rc<Clip>>> = RefCell::new(HashMap::new());
    pub(in crate::stage::browser) static PLAYBACK: RefCell<Playback> = RefCell::new(Playback::default());
    /// The iridescence lookup once fetched (`None` until then, and for
    /// good when the site has none); survives canvas remounts.
    pub(in crate::stage::browser) static IRIDESCENCE: RefCell<Option<Rc<viewer::Image>>> = const { RefCell::new(None) };
    /// The animated dyes' programs once fetched (`None` until then, and
    /// for good when the site has none); survives canvas remounts.
    pub(in crate::stage::browser) static DYE_ANIMATIONS: RefCell<Option<viewer::DyeAnimations>> = const { RefCell::new(None) };
    /// The cross-item rules once fetched (`None` until then, and for
    /// good when the site has none); survives canvas remounts.
    pub(in crate::stage::browser) static COOP: RefCell<Option<viewer::CoopTable>> = const { RefCell::new(None) };
    /// The game's own materials once fetched (`None` until then, and
    /// for good when the site has none); survives canvas remounts.
    pub(in crate::stage::browser) static EFFECTS: RefCell<Option<Rc<viewer::EffectTable>>> = const { RefCell::new(None) };
    pub(in crate::stage::browser) static JOINT_DRAG: RefCell<Option<JointDrag>> = const { RefCell::new(None) };
}

pub(in crate::stage::browser) fn with_state(f: impl FnOnce(&mut State)) {
    STATE.with_borrow_mut(|state| {
        if let Some(state) = state {
            f(state);
        }
    });
}

pub(in crate::stage::browser) fn viewer_body(body: Body) -> viewer::Body {
    match body {
        Body::Male => viewer::Body::Male,
        Body::Female => viewer::Body::Female,
    }
}

/// The effort this screen is worth: [`Quality::Light`] on a phone.
pub(in crate::stage::browser) fn screen_quality() -> Quality {
    let phone = window()
        .match_media(PHONE_QUERY)
        .ok()
        .flatten()
        .is_some_and(|query| query.matches());
    if phone { Quality::Light } else { Quality::Full }
}
