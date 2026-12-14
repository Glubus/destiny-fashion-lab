//! The 3D canvas. Server side it is an empty `<canvas>`; in the browser it
//! holds a [`viewer::Scene`] fed by the editor's slots.

use leptos::{ev, html, prelude::*};

use crate::{
    outfit::{Editor, PanelTab},
    pose::JointId,
};

/// Loading state shown over the canvas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StageStatus {
    pub loading: usize,
    pub error: Option<String>,
}

#[component]
pub fn Stage(editor: Editor) -> impl IntoView {
    let canvas = NodeRef::<html::Canvas>::new();
    let status = RwSignal::new(StageStatus::default());
    // Where each joint of `JointId::all()` shows on the canvas.
    let markers = RwSignal::new(Markers::new());

    #[cfg(feature = "hydrate")]
    {
        // Loads go to this page's scene: on a page reached by navigation
        // the canvas comes after the first run of the effects, while the
        // previous page's scene is still the current one.
        let mounted = RwSignal::new(false);
        Effect::new(move |_| {
            if let Some(canvas) = canvas.get() {
                browser::mount(canvas, status, markers);
                mounted.set(true);
            }
        });
        Effect::new(move |_| editor.pose.with(browser::set_pose));
        Effect::new(move |_| {
            browser::set_animation(editor.animation.get(), editor.playing.get(), status);
        });
        // The animation clock stops with the stage; the next one restarts it.
        on_cleanup(browser::unmount);
        Effect::new(move |_| {
            if mounted.get() {
                browser::want_weapon(editor.weapon.get(), editor.body.get(), editor, status);
            }
        });
        Effect::new(move |_| {
            if !mounted.get() {
                return;
            }
            let body = editor.body.get();
            let class = editor.class.get();
            for slot in crate::outfit::Slot::ALL {
                let pick = editor.slot(slot).get();
                let default = class.default_armor(slot);
                browser::want(slot.index(), pick, default, body, editor, status);
            }
        });
    }
    view! {
        <div class="viewport">
            <canvas
                node_ref=canvas
                class="stage"
                on:pointerdown=|e| pointer_down(&e)
                on:pointermove=|e| pointer_move(&e)
                on:pointerup=|e| pointer_up(&e)
                on:pointercancel=|e| pointer_up(&e)
                on:wheel=|e| wheel(&e)
            ></canvas>
            <JointMarkers editor markers/>
        </div>
        <div class="stage-status">
            {move || {
                let status = status.get();
                if let Some(error) = status.error {
                    format!("Loading failed: {error}")
                } else if status.loading > 0 {
                    "Loading models…".to_owned()
                } else {
                    String::new()
                }
            }}
        </div>
    }
}

/// Screen positions of the joints, as fractions of the canvas from its
/// top-left corner; `None` when not shown.
type Markers = Vec<Option<[f32; 2]>>;

/// The joints over the stage, while the pose tab's joint adjustments are
/// open: pressing one picks it, dragging it moves it. An animation has no
/// joints to move.
#[component]
fn JointMarkers(editor: Editor, markers: RwSignal<Markers>) -> impl IntoView {
    view! {
        <div
            class="joints"
            hidden=move || {
                editor.tab.get() != PanelTab::Pose || !editor.adjusting.get()
                    || editor.animation.get().is_some()
            }
        >
            {JointId::all()
                .into_iter()
                .enumerate()
                .map(|(index, joint)| {
                    let at = move || markers.with(|m| m.get(index).copied().flatten());
                    let percent = move |axis: usize| {
                        at().map(|at| format!("{}%", at[axis] * 100.0)).unwrap_or_default()
                    };
                    let shown = move || joint.shows_marker(editor.joint.get());
                    view! {
                        <button
                            class="joint"
                            class:selected=move || editor.joint.get() == joint
                            hidden=move || at().is_none() || !shown()
                            style:left=move || percent(0)
                            style:top=move || percent(1)
                            title=joint.label()
                            aria-label=joint.label()
                            on:pointerdown=move |e| joint_down(&e, joint, editor)
                        ></button>
                    }
                })
                .collect_view()}
        </div>
    }
}

fn joint_down(event: &ev::PointerEvent, joint: JointId, editor: Editor) {
    editor.joint.set(joint);
    #[cfg(feature = "hydrate")]
    browser::joint_down(event, joint, editor);
    #[cfg(not(feature = "hydrate"))]
    let _ = event;
}

fn pointer_down(event: &ev::PointerEvent) {
    #[cfg(feature = "hydrate")]
    browser::pointer_down(event);
    #[cfg(not(feature = "hydrate"))]
    let _ = event;
}

fn pointer_move(event: &ev::PointerEvent) {
    #[cfg(feature = "hydrate")]
    browser::pointer_move(event);
    #[cfg(not(feature = "hydrate"))]
    let _ = event;
}

fn pointer_up(event: &ev::PointerEvent) {
    #[cfg(feature = "hydrate")]
    browser::pointer_up(event);
    #[cfg(not(feature = "hydrate"))]
    let _ = event;
}

fn wheel(event: &ev::WheelEvent) {
    #[cfg(feature = "hydrate")]
    browser::wheel(event);
    #[cfg(not(feature = "hydrate"))]
    let _ = event;
}

/// The stage as a 1200×630 WebP (the size of `og:image`), base64 encoded
/// for the save request, the guardian in `pose` if given (else as shown);
/// `None` when there is no 3D scene or the browser cannot encode WebP.
#[cfg(feature = "hydrate")]
pub fn capture_preview(pose: Option<&crate::pose::PoseAngles>) -> Option<String> {
    browser::preview(pose)
}

/// The pose of the frame on the stage, to carry on from it by hand.
#[cfg(feature = "hydrate")]
pub fn frozen_pose() -> Option<crate::pose::PoseAngles> {
    browser::frozen_pose()
}

#[cfg(feature = "hydrate")]
pub(crate) mod browser {
    use std::{cell::RefCell, collections::HashMap, rc::Rc};

    use leptos::{
        ev,
        prelude::*,
        task::spawn_local,
        wasm_bindgen::{JsCast, closure::Closure},
    };
    use viewer::{Cdn, Clip, Joint, LoadedItem, Pose, Quality, Rig, SLOTS, Scene, Skeleton};
    use web_sys::HtmlCanvasElement;

    use super::{Markers, StageStatus};
    use crate::{
        api::client,
        motion::Animation,
        outfit::{Body, Editor, Label, SlotPick, WeaponPick},
        pose::{Drag, JointId, JointTip, PoseAngles},
        touch::{Gesture, Pointers},
    };

    /// Phones: a touch screen in a window as narrow as the phone layout
    /// (the breakpoint of `editor.css`).
    const PHONE_QUERY: &str = "(pointer: coarse) and (max-width: 760px)";
    /// The server's copy of Bungie's CDN (`/cdn`), same origin.
    const CDN_PATH: &str = "/cdn";
    /// Zoom factor per pixel of wheel scroll.
    const ZOOM_PER_PIXEL: f64 = 0.001;
    /// Size of the preview image, as the server wants it.
    const PREVIEW_SIZE: (u32, u32) = (1200, 630);
    /// WebP quality of the preview, 0 to 1.
    const PREVIEW_QUALITY: f64 = 0.85;

    /// What a slot or the hand shows: for a slot, the ornament's model when
    /// set, else the item's, dyed by the shader; the class's default armor
    /// when empty.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Want {
        model: u32,
        shader: Option<u32>,
        body: Body,
    }

    impl Want {
        /// What `pick` shows in a slot whose empty look is `default` armor.
        pub fn slot(pick: SlotPick, default: u32, body: Body) -> Self {
            match pick.item {
                Some(item) => Self {
                    model: pick.ornament.unwrap_or(item),
                    shader: pick.shader,
                    body,
                },
                None => Self {
                    model: default,
                    shader: None,
                    body,
                },
            }
        }

        /// What the hand holds.
        pub fn weapon(pick: WeaponPick, body: Body) -> Self {
            Self {
                model: pick.model(),
                shader: pick.shader,
                body,
            }
        }

        /// The cache keys of the items this loads: the model, then the shader.
        pub fn items(self) -> impl Iterator<Item = (u32, Body)> {
            std::iter::once(self.model)
                .chain(self.shader)
                .map(move |hash| (hash, self.body))
        }
    }

    /// Hands a loaded entry's name to the editor.
    pub type Learn = Rc<dyn Fn(u32, Label)>;

    fn learner(editor: Editor) -> Learn {
        Rc::new(move |hash, label| {
            editor.labels.update(|labels| {
                labels.insert(hash, label);
            });
        })
    }

    struct State {
        scene: Scene,
        canvas: HtmlCanvasElement,
        /// How much the scene spends per frame, fixed with the scene.
        quality: Quality,
        wanted: [Option<Want>; SLOTS],
        /// What is touching the canvas.
        pointers: Pointers,
        frame_pending: bool,
        markers: RwSignal<Markers>,
        /// Where a shader that fails to build is reported.
        status: RwSignal<StageStatus>,
        /// The weapon asked for.
        weapon: Option<Want>,
    }

    /// A joint marker being dragged: `anchor` moves as the pointer does,
    /// on the plane facing the camera, and `turn` says which joints turn
    /// to follow it.
    struct JointDrag {
        editor: Editor,
        /// The pointer that holds the marker: the others leave it alone.
        pointer: i32,
        /// The pose when the drag started.
        rig: Rig,
        turn: Turn,
        /// The point that follows the pointer, where it was at the start.
        anchor: [f32; 3],
        /// The point under the pointer at the start, on the plane through
        /// `anchor`.
        grab: [f32; 3],
    }

    /// The joints a drag turns, with their skeleton bones and their angles
    /// when the drag started.
    enum Turn {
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
    struct Rigging {
        skeleton: Skeleton,
        /// Skeleton index of each marker of `JointId::all()`.
        markers: Vec<Option<usize>>,
        /// The pose shown.
        rig: Rig,
    }

    /// The animation on the guardian, and where it stands.
    #[derive(Default)]
    struct Playback {
        /// The animation asked for.
        wanted: Option<Animation>,
        /// Its frames, once in.
        clip: Option<Rc<Clip>>,
        /// The animation moves, as far as the editor goes (else it holds).
        playing: bool,
        /// Seconds into the clip, as of `since`.
        position: f32,
        /// `Date.now()` when `position` was last settled, in milliseconds.
        since: f64,
    }

    impl Playback {
        /// The clip is on the guardian and its clock runs.
        fn running(&self) -> bool {
            self.playing && self.clip.is_some()
        }

        /// Brings `position` up to `now`.
        fn settle(&mut self, now: f64) {
            if let (true, Some(clip)) = (self.running(), &self.clip) {
                let elapsed = ((now - self.since) / 1000.0) as f32;
                self.position = (self.position + elapsed).rem_euclid(clip.duration());
            }
            self.since = now;
        }

        /// The frames shown: the animation's, once it is in.
        fn clip(&self) -> Option<&Rc<Clip>> {
            self.wanted.and(self.clip.as_ref())
        }
    }

    /// A decoded item and its name.
    type Cached = (Label, Rc<LoadedItem>);
    type PendingLoad = futures_util::future::Shared<
        futures_util::future::LocalBoxFuture<'static, Result<Cached, String>>,
    >;

    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
        /// Decoded items and their names, by hash and body; survives canvas
        /// remounts, and gives each new page's editor its labels.
        static CACHE: RefCell<HashMap<(u32, Body), Cached>> = RefCell::new(HashMap::new());
        /// Item loads under way: slots asking for the same item (a shader
        /// on several pieces) share one request, download and decode.
        static PENDING: RefCell<HashMap<(u32, Body), PendingLoad>> = RefCell::new(HashMap::new());
        static CDN_CLIENT: Cdn = Cdn::server(&cdn_base());
        /// Once the skeleton is in; survives canvas remounts.
        static RIGGING: RefCell<Option<Rigging>> = const { RefCell::new(None) };
        /// The pose the editor asks for, applied once the skeleton is in.
        static POSE: RefCell<Pose> = RefCell::new(Pose::default());
        /// Animations decoded so far, by id.
        static CLIPS: RefCell<HashMap<&'static str, Rc<Clip>>> = RefCell::new(HashMap::new());
        static PLAYBACK: RefCell<Playback> = RefCell::new(Playback::default());
        /// The iridescence lookup once fetched (`None` until then, and for
        /// good when the site has none); survives canvas remounts.
        static IRIDESCENCE: RefCell<Option<Rc<viewer::Image>>> = const { RefCell::new(None) };
        /// The animated dyes' programs once fetched (`None` until then, and
        /// for good when the site has none); survives canvas remounts.
        static DYE_ANIMATIONS: RefCell<Option<viewer::DyeAnimations>> = const { RefCell::new(None) };
        /// The cross-item rules once fetched (`None` until then, and for
        /// good when the site has none); survives canvas remounts.
        static COOP: RefCell<Option<viewer::CoopTable>> = const { RefCell::new(None) };
        /// The game's own materials once fetched (`None` until then, and
        /// for good when the site has none); survives canvas remounts.
        static EFFECTS: RefCell<Option<Rc<viewer::EffectTable>>> = const { RefCell::new(None) };
        static JOINT_DRAG: RefCell<Option<JointDrag>> = const { RefCell::new(None) };
    }

    /// Absolute URL of the server's CDN copy: reqwest wants absolute URLs.
    fn cdn_base() -> String {
        let origin = web_sys::window()
            .and_then(|w| w.location().origin().ok())
            .unwrap_or_default();
        format!("{origin}{CDN_PATH}")
    }

    /// The client of the server's CDN copy, shared by everything that loads
    /// models.
    pub fn cdn() -> Cdn {
        CDN_CLIENT.with(Clone::clone)
    }

    fn with_state(f: impl FnOnce(&mut State)) {
        STATE.with_borrow_mut(|state| {
            if let Some(state) = state {
                f(state);
            }
        });
    }

    fn viewer_body(body: Body) -> viewer::Body {
        match body {
            Body::Male => viewer::Body::Male,
            Body::Female => viewer::Body::Female,
        }
    }

    /// The effort this screen is worth: [`Quality::Light`] on a phone.
    fn screen_quality() -> Quality {
        let phone = window()
            .match_media(PHONE_QUERY)
            .ok()
            .flatten()
            .is_some_and(|query| query.matches());
        if phone { Quality::Light } else { Quality::Full }
    }

    /// Starts a scene on `canvas`, replacing the one of a previous page.
    pub fn mount(
        canvas: HtmlCanvasElement,
        status: RwSignal<StageStatus>,
        markers: RwSignal<Markers>,
    ) {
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
    /// panels around it folding.
    fn observe_size(canvas: &HtmlCanvasElement) {
        let redraw = Closure::<dyn FnMut()>::new(redraw);
        if let Ok(observer) = web_sys::ResizeObserver::new(redraw.as_ref().unchecked_ref()) {
            observer.observe(canvas);
        }
        // The observer calls it for as long as the canvas lives.
        redraw.forget();
    }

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
    async fn load_iridescence() {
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
    async fn load_dye_animations() {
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
    async fn load_coop() {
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
    async fn load_effects() {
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

    /// The model and the shader of `want`, if both are decoded and kept.
    fn cached(want: Want) -> Option<(Rc<LoadedItem>, Option<Rc<LoadedItem>>)> {
        CACHE.with_borrow(|cache| {
            let model = cache.get(&(want.model, want.body))?.1.clone();
            let shader = match want.shader {
                Some(hash) => Some(cache.get(&(hash, want.body))?.1.clone()),
                None => None,
            };
            Some((model, shader))
        })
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

    /// Asks for the pose the editor holds.
    pub fn set_pose(angles: &crate::pose::PoseAngles) {
        POSE.set(pose_of(angles));
        apply_pose();
    }

    pub fn pose_of(angles: &crate::pose::PoseAngles) -> Pose {
        let joints = angles
            .bones()
            .map(|(bone, degrees)| Joint {
                bone: bone.to_owned(),
                degrees,
            })
            .collect();
        Pose { joints }
    }

    fn apply_pose() {
        update_rig();
        redraw();
    }

    /// Puts the guardian in the pose of the moment: the animation's frame,
    /// or the editor's pose.
    fn update_rig() {
        RIGGING.with_borrow_mut(|rigging| {
            let Some(rigging) = rigging else {
                return;
            };
            let animated = PLAYBACK.with_borrow(|playback| {
                let clip = playback.clip()?;
                Some(Rig::animated(
                    &rigging.skeleton,
                    &clip.at(playback.position),
                ))
            });
            rigging.rig = animated
                .unwrap_or_else(|| POSE.with_borrow(|pose| Rig::new(&rigging.skeleton, pose)));
            with_state(|state| state.scene.set_pose(Some(&rigging.rig)));
        });
    }

    /// Asks for `wanted` to play (`None`: the editor's pose), moving or
    /// holding its frame. Loads the clip unless it is in or on its way;
    /// meanwhile the animation on the guardian goes on, so that it does not
    /// stop dead for the download.
    pub fn set_animation(wanted: Option<Animation>, playing: bool, status: RwSignal<StageStatus>) {
        let mut missing = None;
        PLAYBACK.with_borrow_mut(|playback| {
            playback.settle(js_sys::Date::now());
            if playback.wanted != wanted {
                let cached =
                    wanted.and_then(|a| CLIPS.with_borrow(|clips| clips.get(a.id()).cloned()));
                if cached.is_none() {
                    missing = wanted;
                }
                // Only an animation already moving keeps going until the
                // next one is in; from the pose, or back to it, the switch
                // is at once.
                if cached.is_some() || wanted.is_none() || playback.wanted.is_none() {
                    playback.clip = cached;
                    playback.position = 0.0;
                }
                playback.wanted = wanted;
            }
            playback.playing = playing;
        });
        if let Some(animation) = missing {
            load_clip(animation, status);
        }
        apply_pose();
    }

    /// The clock stops with the stage: its canvas is going away.
    pub fn unmount() {
        PLAYBACK.with_borrow_mut(|playback| {
            playback.settle(js_sys::Date::now());
            playback.playing = false;
        });
    }

    fn load_clip(animation: Animation, status: RwSignal<StageStatus>) {
        status.update(|s| s.loading += 1);
        spawn_local(async move {
            let loaded = fetch_clip(animation).await;
            status.update(|s| s.loading -= 1);
            match loaded {
                Ok(clip) => {
                    let clip = Rc::new(clip);
                    CLIPS.with_borrow_mut(|clips| clips.insert(animation.id(), clip.clone()));
                    PLAYBACK.with_borrow_mut(|playback| {
                        if playback.wanted == Some(animation) {
                            playback.settle(js_sys::Date::now());
                            playback.position = 0.0;
                            playback.clip = Some(clip);
                        }
                    });
                    apply_pose();
                }
                Err(error) => {
                    status.update(|s| {
                        s.error = Some(format!("{} unavailable: {error}", animation.label()))
                    });
                }
            }
        });
    }

    /// The clip, made for the skeleton: the one in use, else downloaded
    /// (the browser keeps it, so asking again is cheap).
    async fn fetch_clip(animation: Animation) -> Result<Clip, viewer::Error> {
        let cdn = CDN_CLIENT.with(Clone::clone);
        let known = RIGGING.with_borrow(|rigging| rigging.as_ref().map(|r| r.skeleton.clone()));
        let skeleton = match known {
            Some(skeleton) => skeleton,
            None => cdn.skeleton().await?,
        };
        cdn.animation(animation.clip(), &skeleton).await
    }

    /// The pose of the frame on the stage.
    pub fn frozen_pose() -> Option<PoseAngles> {
        RIGGING.with_borrow(|rigging| {
            let rigging = rigging.as_ref()?;
            Some(PoseAngles::from_joints(
                rigging
                    .rig
                    .joints(&rigging.skeleton)
                    .into_iter()
                    .map(|joint| (joint.bone, joint.degrees)),
            ))
        })
    }

    /// Where the joints showed in the frame just drawn.
    fn marker_positions(scene: &Scene) -> Markers {
        RIGGING.with_borrow(|rigging| {
            rigging.as_ref().map_or_else(Vec::new, |rigging| {
                rigging
                    .markers
                    .iter()
                    .map(|bone| bone.and_then(|b| scene.screen_position(rigging.rig.position(b))))
                    .collect()
            })
        })
    }

    /// Starts dragging `joint`'s marker.
    pub fn joint_down(event: &ev::PointerEvent, joint: JointId, editor: Editor) {
        event.prevent_default();
        let screen = screen_point(event);
        let angles = |joint| editor.pose.with_untracked(|pose| pose.get(joint));
        let drag = RIGGING.with_borrow(|rigging| {
            let rigging = rigging.as_ref()?;
            let (skeleton, rig) = (&rigging.skeleton, &rigging.rig);
            let bone_of = |joint: JointId| skeleton.index(&joint.marker_bone());
            let marker = bone_of(joint)?;
            let one = |turned: JointId| -> Option<Turn> {
                let bone = bone_of(turned)?;
                Some(Turn::One {
                    joint: turned,
                    bone,
                    start: angles(turned),
                    pivot: rig.position(bone),
                })
            };
            let (turn, anchor) = match joint.drag() {
                Drag::Bend => {
                    let rest_tip = match joint.tip() {
                        JointTip::Bone(tip) => skeleton.bones[skeleton.index(&tip)?].translation,
                        JointTip::Offset(offset) => add(skeleton.bones[marker].translation, offset),
                    };
                    (one(joint)?, rig.moved(marker, rest_tip))
                }
                Drag::Swing(parent) => (one(parent)?, rig.position(marker)),
                Drag::Reach(upper, lower) => (
                    Turn::Limb {
                        joints: [upper, lower],
                        bones: [bone_of(upper)?, bone_of(lower)?, marker],
                        start: [angles(upper), angles(lower)],
                    },
                    rig.position(marker),
                ),
            };
            let grab = STATE.with_borrow(|state| {
                state
                    .as_ref()
                    .and_then(|state| state.scene.point_under(screen?, anchor))
            })?;
            Some(JointDrag {
                editor,
                pointer: event.pointer_id(),
                rig: rig.clone(),
                turn,
                anchor,
                grab,
            })
        });
        if drag.is_some() {
            JOINT_DRAG.set(drag);
            // The canvas follows the pointer from here: see `pointer_move`.
            with_state(|state| {
                let _ = state.canvas.set_pointer_capture(event.pointer_id());
            });
        }
    }

    /// Where `event` is on the canvas, as fractions from its top-left
    /// corner.
    fn screen_point(event: &ev::PointerEvent) -> Option<[f32; 2]> {
        STATE.with_borrow(|state| {
            let rect = state.as_ref()?.canvas.get_bounding_client_rect();
            (rect.width() > 0.0 && rect.height() > 0.0).then(|| {
                [
                    ((f64::from(event.client_x()) - rect.left()) / rect.width()) as f32,
                    ((f64::from(event.client_y()) - rect.top()) / rect.height()) as f32,
                ]
            })
        })
    }

    fn drag_joint(event: &ev::PointerEvent) {
        let Some(screen) = screen_point(event) else {
            return;
        };
        let turns = JOINT_DRAG.with_borrow(|drag| {
            let drag = drag.as_ref()?;
            let under = STATE
                .with_borrow(|state| state.as_ref()?.scene.point_under(screen, drag.anchor))?;
            let target = add(drag.anchor, sub(under, drag.grab));
            let turns = match drag.turn {
                Turn::One {
                    joint,
                    bone,
                    start,
                    pivot,
                } => {
                    let from = sub(drag.anchor, pivot);
                    vec![(
                        joint,
                        drag.rig.turned(bone, start, from, sub(target, pivot)),
                    )]
                }
                Turn::Limb {
                    joints,
                    bones,
                    start,
                } => {
                    let [upper, lower] = drag.rig.reach(bones, start, target);
                    vec![(joints[0], upper), (joints[1], lower)]
                }
            };
            Some((drag.editor, turns))
        });
        if let Some((editor, turns)) = turns {
            let symmetric = editor.symmetric.get_untracked();
            editor.pose.update(|pose| {
                for (joint, angles) in turns {
                    pose.turn(joint, angles.map(f32::round), symmetric);
                }
            });
        }
    }

    fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }

    fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
        [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
    }

    /// Puts `pick` in the guardian's hand, loading it for `body` unless
    /// already asked for.
    pub fn want_weapon(
        pick: WeaponPick,
        body: Body,
        editor: Editor,
        status: RwSignal<StageStatus>,
    ) {
        let want = Want::weapon(pick, body);
        let mut changed = false;
        with_state(|state| {
            if state.weapon != Some(want) {
                state.weapon = Some(want);
                changed = true;
            }
        });
        if !changed {
            return;
        }
        status.update(|s| s.loading += 1);
        spawn_local(async move {
            let loaded = load(want, learner(editor)).await;
            status.update(|s| s.loading -= 1);
            match loaded {
                Ok((weapon, shader)) => {
                    with_state(|state| {
                        if state.weapon == Some(want) {
                            state.scene.set_weapon(Some(&weapon), shader.as_deref());
                        }
                    });
                    redraw();
                }
                Err(error) => status.update(|s| s.error = Some(error)),
            }
        });
    }

    /// Asks for `pick` in slot `index`, `default` armor when it is empty;
    /// loads what it needs unless it is already shown or on its way.
    pub fn want(
        index: usize,
        pick: SlotPick,
        default: u32,
        body: Body,
        editor: Editor,
        status: RwSignal<StageStatus>,
    ) {
        let want = Want::slot(pick, default, body);
        let mut changed = false;
        with_state(|state| {
            if state.wanted[index] != Some(want) {
                state.wanted[index] = Some(want);
                changed = true;
            }
        });
        if !changed {
            return;
        }
        status.update(|s| {
            s.loading += 1;
            s.error = None;
        });
        spawn_local(async move {
            let loaded = load(want, learner(editor)).await;
            status.update(|s| s.loading -= 1);
            match loaded {
                Ok((model, shader)) => {
                    with_state(|state| {
                        if state.wanted[index] == Some(want) {
                            state.scene.set_slot(index, Some(&model), shader.as_deref());
                        }
                    });
                    redraw();
                }
                Err(error) => status.update(|s| s.error = Some(error)),
            }
        });
    }

    /// The model and the shader of `want`, loaded; `learn` hears the names.
    pub async fn load(
        want: Want,
        learn: Learn,
    ) -> Result<(Rc<LoadedItem>, Option<Rc<LoadedItem>>), String> {
        // Both downloads at once: an item and its shader share no file.
        let shader = async {
            match want.shader {
                Some(hash) => load_item(hash, want.body, learn.clone()).await.map(Some),
                None => Ok(None),
            }
        };
        futures_util::future::try_join(load_item(want.model, want.body, learn.clone()), shader)
            .await
    }

    /// Whether the item is decoded and kept.
    pub fn is_cached(hash: u32, body: Body) -> bool {
        CACHE.with_borrow(|cache| cache.contains_key(&(hash, body)))
    }

    /// Forgets a decoded item (a scene that has it keeps its own copy, the
    /// next one to ask loads it again).
    pub fn evict(hash: u32, body: Body) {
        CACHE.with_borrow_mut(|cache| cache.remove(&(hash, body)));
    }

    async fn load_item(hash: u32, body: Body, learn: Learn) -> Result<Rc<LoadedItem>, String> {
        if let Some((label, item)) = CACHE.with_borrow(|cache| cache.get(&(hash, body)).cloned()) {
            learn(hash, label);
            return Ok(item);
        }
        let pending = PENDING.with_borrow_mut(|pending| {
            pending
                .entry((hash, body))
                .or_insert_with(|| {
                    use futures_util::FutureExt;
                    let cdn = CDN_CLIENT.with(Clone::clone);
                    let learn = learn.clone();
                    async move {
                        let (label, item) = client::item(hash).await?;
                        // The name shows while the files download.
                        learn(hash, label.clone());
                        let loaded = cdn
                            .load(&item, viewer_body(body))
                            .await
                            .map_err(|e| e.to_string())?;
                        Ok((label, Rc::new(loaded)))
                    }
                    .boxed_local()
                    .shared()
                })
                .clone()
        });
        let loaded = pending.await;
        PENDING.with_borrow_mut(|pending| pending.remove(&(hash, body)));
        let (label, loaded) = loaded?;
        learn(hash, label.clone());
        CACHE.with_borrow_mut(|cache| cache.insert((hash, body), (label, loaded.clone())));
        Ok(loaded)
    }

    /// Renders the scene offscreen at [`PREVIEW_SIZE`], the guardian in
    /// `pose` if given (the stage gets its own back after), and encodes it
    /// with a scratch 2D canvas: `putImageData`, then `toDataURL`.
    pub fn preview(pose: Option<&crate::pose::PoseAngles>) -> Option<String> {
        use leptos::wasm_bindgen::{Clamped, JsCast, JsValue};
        use web_sys::{CanvasRenderingContext2d, ImageData};

        let (width, height) = PREVIEW_SIZE;
        let shown = pose.map(|pose| POSE.replace(pose_of(pose)));
        if shown.is_some() {
            update_rig();
        }
        let mut pixels = None;
        with_state(|state| pixels = Some(state.scene.snapshot(width, height)));
        if let Some(shown) = shown {
            POSE.set(shown);
            apply_pose();
        }
        let pixels = pixels?;
        let canvas: HtmlCanvasElement =
            document().create_element("canvas").ok()?.dyn_into().ok()?;
        canvas.set_width(width);
        canvas.set_height(height);
        let context: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
        let image =
            ImageData::new_with_u8_clamped_array_and_sh(Clamped(pixels.as_slice()), width, height)
                .ok()?;
        context.put_image_data(&image, 0.0, 0.0).ok()?;
        let url = canvas
            .to_data_url_with_type_and_encoder_options(
                "image/webp",
                &JsValue::from_f64(PREVIEW_QUALITY),
            )
            .ok()?;
        // A browser that cannot encode WebP answers with a PNG.
        url.strip_prefix("data:image/webp;base64,")
            .map(str::to_owned)
    }

    /// Schedules a frame.
    pub fn redraw() {
        let mut schedule = false;
        with_state(|state| {
            if !state.frame_pending {
                state.frame_pending = true;
                schedule = true;
            }
        });
        if schedule {
            request_animation_frame(draw);
        }
    }

    fn draw() {
        let moving = PLAYBACK.with_borrow_mut(|playback| {
            playback.settle(js_sys::Date::now());
            playback.running()
        });
        if moving {
            update_rig();
        }
        let mut shown = None;
        let mut failed = None;
        let mut mounted = false;
        // A part that moves by itself keeps frames coming too.
        let mut alive = false;
        with_state(|state| {
            state.frame_pending = false;
            mounted = state.canvas.is_connected();
            let ratio = state.quality.pixel_ratio(window().device_pixel_ratio());
            let width = (f64::from(state.canvas.client_width()) * ratio).round() as u32;
            let height = (f64::from(state.canvas.client_height()) * ratio).round() as u32;
            if width == 0 || height == 0 {
                return;
            }
            if state.canvas.width() != width || state.canvas.height() != height {
                state.canvas.set_width(width);
                state.canvas.set_height(height);
            }
            state
                .scene
                .set_time((js_sys::Date::now() / 1000.0 % 3600.0) as f32);
            state.scene.render_to_canvas(width, height);
            alive = state.scene.animated();
            shown = Some((state.markers, marker_positions(&state.scene)));
            // The parts it could not build are missing from the frame.
            failed = viewer::take_shader_error().map(|error| (state.status, error));
        });
        if let Some((status, error)) = failed {
            status.update(|s| s.error = Some(format!("drawing: {error}")));
        }
        if let Some((markers, positions)) = shown
            && markers.with_untracked(|m| *m != positions)
        {
            markers.set(positions);
        }
        // Frames keep coming while something moves, and only then.
        if (moving || alive) && mounted {
            redraw();
        }
    }

    /// Where `event` is, in client pixels.
    fn client_point(event: &ev::PointerEvent) -> [f64; 2] {
        [f64::from(event.client_x()), f64::from(event.client_y())]
    }

    /// The pointer that is moving a joint, if one is.
    fn joint_pointer() -> Option<i32> {
        JOINT_DRAG.with_borrow(|drag| drag.as_ref().map(|drag| drag.pointer))
    }

    pub fn pointer_down(event: &ev::PointerEvent) {
        // A finger on a joint owns the gesture: another one does not
        // start a pinch.
        if joint_pointer().is_some() {
            return;
        }
        with_state(|state| {
            state
                .pointers
                .press(event.pointer_id(), client_point(event));
            let _ = state.canvas.set_pointer_capture(event.pointer_id());
        });
    }

    pub fn pointer_move(event: &ev::PointerEvent) {
        match joint_pointer() {
            Some(pointer) if pointer == event.pointer_id() => drag_joint(event),
            Some(_) => {}
            None => move_camera(event),
        }
    }

    /// Turns or zooms the camera as the pointers on the canvas say.
    fn move_camera(event: &ev::PointerEvent) {
        let mut moved = false;
        with_state(|state| {
            let Some(gesture) = state
                .pointers
                .moved(event.pointer_id(), client_point(event))
            else {
                return;
            };
            match gesture {
                Gesture::Orbit([dx, dy]) => state.scene.orbit(dx, dy),
                Gesture::Pinch(factor) => state.scene.zoom(factor),
            }
            moved = true;
        });
        if moved {
            redraw();
        }
    }

    pub fn pointer_up(event: &ev::PointerEvent) {
        let id = event.pointer_id();
        if joint_pointer() == Some(id) {
            JOINT_DRAG.set(None);
        }
        with_state(|state| {
            state.pointers.release(id);
            let _ = state.canvas.release_pointer_capture(id);
        });
    }

    pub fn wheel(event: &ev::WheelEvent) {
        let factor = (event.delta_y() * ZOOM_PER_PIXEL).exp() as f32;
        with_state(|state| state.scene.zoom(factor));
        redraw();
    }
}
