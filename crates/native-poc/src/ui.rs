//! The GPUI shell over `panel::Panel`, laid out as the web editor is: the
//! site header, then the three columns of `EditorLayout` (the armor column,
//! the stage with its floating bar and status line, the outfit column), or
//! on a phone the stage on top, the tab row and one column under it. Every
//! colour, radius, length and type size comes from `tokens`, which `build.rs`
//! reads out of the web app's own sheets; there is no literal here.
//!
//! `--ui` is the only path that opens a window, and it opens hidden and
//! inactive unless `--windowed` says otherwise.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use gpui::{
    App, Context, FocusHandle, IntoElement, MouseButton, Point, Render, RenderImage, Window,
    WindowBounds, WindowOptions, div, img, prelude::*,
};
use gpui_platform::application;

use crate::gpu::StageView;
use crate::item;
use crate::log::detail;
use crate::math::Camera;
use crate::panel::{self, Entry, Layout, Panel, PhoneTab, Tab, Target};
use crate::store::{self, Net};
use crate::tokens::{self, px};
use dfl_types::outfit::Kind;
use dfl_types::pose::{JointId, PoseAngles};

/// The shell's scene cache key: the class, the shader and the sorted item
/// hashes (order-independent).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneKey {
    class: String,
    shader: u32,
    items: Vec<u32>,
}

impl SceneKey {
    #[must_use]
    pub fn of(outfit: &panel::Outfit) -> Self {
        let mut items: Vec<u32> = outfit.items.iter().map(|(_, hash)| *hash).collect();
        items.sort_unstable();
        Self {
            class: outfit.class.clone(),
            shader: outfit.shader.unwrap_or(0),
            items,
        }
    }
}

/// The scenes already loaded, at most [`SceneCache::CAPACITY`], least
/// recently used evicted first.
#[derive(Default)]
pub struct SceneCache {
    entries: Vec<(SceneKey, item::Scene)>,
    pub hits: u32,
    pub misses: u32,
}

impl SceneCache {
    /// Eight scenes is about 80-100 MB of vertices and plates.
    pub const CAPACITY: usize = 8;

    /// The scene for `key`, moved to the most recently used end.
    pub fn take(&mut self, key: &SceneKey) -> Option<item::Scene> {
        let at = self.entries.iter().position(|(known, _)| known == key)?;
        let (key, scene) = self.entries.remove(at);
        let copy = scene.clone();
        self.entries.push((key, scene));
        self.hits += 1;
        Some(copy)
    }

    /// Adds a scene, evicting the least recently used past the capacity.
    pub fn insert(&mut self, key: SceneKey, scene: &item::Scene) {
        if self.entries.iter().any(|(known, _)| *known == key) {
            return;
        }
        if self.entries.len() >= Self::CAPACITY {
            self.entries.remove(0);
        }
        self.entries.push((key, scene.clone()));
    }

    /// How many scenes are kept.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

/// The clip a pose-tab press is fetching: its reply and when it started.
type ClipLoad = (
    std::sync::mpsc::Receiver<Result<(Arc<tgx::Skeleton>, Arc<tgx::Clip>), String>>,
    std::time::Instant,
);

pub struct Shell {
    pub panel: Panel,
    /// The origin the catalog, the icons and the CDN are read from.
    origin: String,
    /// Every download goes through this: the store is the local asset
    /// library, and `--offline` makes a miss an error.
    pub net: Arc<Net>,
    /// The scene the stage shows, the camera on it, and the frame in hand.
    scene: Option<item::Scene>,
    camera: Option<Camera>,
    /// The offscreen stages, one per size: the drag's half resolution and
    /// the release's full one both stay warm.
    stages: Vec<([u32; 2], StageView)>,
    image: Option<Arc<RenderImage>>,
    /// The size the last stage frame rendered at: the drag's half size, or
    /// the release's full one.
    last_frame_size: [u32; 2],
    /// The stage is redrawn only when this is set: the bridge's idle rule.
    stage_dirty: bool,
    /// How many stage renders the shell has asked for, for the logs.
    redraws: std::cell::Cell<u32>,
    /// Auto-rotation, and the reload the last click asked for.
    pub auto_rotate: bool,
    pending: Option<panel::Outfit>,
    /// How many reloads the rail has asked for: the selftest reads it.
    reloads: u32,
    /// Keyboard focus of the stage, and the drag in progress.
    focus: Option<FocusHandle>,
    /// The scenes already loaded, least recently used first.
    cache: SceneCache,
    /// The load in flight: the thread's channel and its start time.
    loading: Option<(
        std::sync::mpsc::Receiver<Result<item::Scene, String>>,
        std::time::Instant,
    )>,
    /// The search row's focus, and whether it holds the keyboard.
    search_focus: Option<FocusHandle>,
    pub search_focused: bool,
    last_point: Option<Point<gpui::Pixels>>,
    dragging: bool,
    /// The stage-status line: the last reload's outcome.
    status: String,
    /// Whether the New menu is open.
    new_open: bool,
    /// Whether the Share menu is open.
    share_open: bool,
    /// Icons already asked for, so a render does not ask twice.
    icons_asked: std::collections::HashSet<String>,
    /// How many icon downloads are still running.
    icons_pending: Arc<AtomicUsize>,
    /// Whether the last layout was the phone's, for the bar's buttons.
    phone_now: bool,
    /// The catalog snapshot: the picker's lists, read before the network.
    snapshot: Option<Arc<crate::catalog::Snapshot>>,
    /// The Settings panel's state: the catalog's version, the store, a
    /// download's progress.
    settings: crate::settings::Settings,
    /// The static pose the stage stands in, and the clip it plays.
    pose: Option<viewer::Pose>,
    clip: Option<Arc<tgx::Clip>>,
    /// Seconds into the clip, and whether it runs.
    clip_time: f32,
    pub playing: bool,
    /// The clip being fetched for an animation tile.
    clip_loading: Option<ClipLoad>,

    /// The detail line of the picker's pick, cached by hash.
    details: std::collections::HashMap<u32, panel::Detail>,
    /// The `/api/items/{hash}` request in flight: the hash and the reply.
    detail_loading: Option<(
        std::sync::mpsc::Receiver<Result<panel::Detail, String>>,
        u32,
    )>,
    /// The tile under the pointer, its card's place, and the window size
    /// the card is clamped inside.
    hover: Option<Entry>,
    hover_at: (f32, f32),
    window_size: (f32, f32),
    /// The capture harness placed the card: mouse moves do not chase it.
    hover_locked: bool,
    /// The generated stick figures, drawn once per key.
    glyphs: std::cell::RefCell<std::collections::HashMap<&'static str, Arc<RenderImage>>>,
    /// The joint angles turned by hand, their world positions and the one
    /// a drag holds. The stage's rect is for hit-testing (window pixels).
    joint_angles: PoseAngles,
    joint_points: Vec<(JointId, [f32; 3])>,
    joint_drag: Option<JointId>,
    stage_origin: (f32, f32),
    stage_size: (f32, f32),
}

impl Shell {
    #[must_use]
    pub fn new(net: Arc<Net>, panel: Panel) -> Self {
        let settings = crate::settings::Settings::open(
            &net.store,
            None,
            crate::settings::Preferences::load(net.store.dir()),
        );
        Self {
            panel,
            origin: item::ORIGIN.to_owned(),
            net,
            scene: None,
            camera: None,
            stages: Vec::new(),
            image: None,
            last_frame_size: [0, 0],
            stage_dirty: true,
            redraws: std::cell::Cell::new(0),
            auto_rotate: true,
            pending: None,
            reloads: 0,
            focus: None,
            cache: SceneCache::default(),
            loading: None,
            search_focus: None,
            search_focused: false,
            last_point: None,
            dragging: false,
            status: String::new(),
            new_open: false,
            share_open: false,
            icons_asked: std::collections::HashSet::new(),
            icons_pending: Arc::new(AtomicUsize::new(0)),
            phone_now: false,
            snapshot: None,
            settings,
            pose: None,
            clip: None,
            clip_time: 0.0,
            playing: false,
            clip_loading: None,
            details: std::collections::HashMap::new(),
            detail_loading: None,
            hover: None,
            hover_at: (0.0, 0.0),
            window_size: (0.0, 0.0),
            hover_locked: false,
            glyphs: std::cell::RefCell::new(std::collections::HashMap::new()),
            joint_angles: PoseAngles::preset(dfl_types::pose::Preset::DEFAULT),
            joint_points: Vec::new(),
            joint_drag: None,
            stage_origin: (0.0, 0.0),
            stage_size: (0.0, 0.0),
        }
    }

    /// The catalog snapshot the pickers read first.
    pub fn with_snapshot(mut self, snapshot: Option<Arc<crate::catalog::Snapshot>>) -> Self {
        self.snapshot = snapshot;
        self.settings = crate::settings::Settings::open(
            &self.net.store,
            self.snapshot.as_deref(),
            self.settings.prefs.clone(),
        );
        self
    }

    /// The Settings panel's state.
    #[must_use]
    pub fn settings(&self) -> &crate::settings::Settings {
        &self.settings
    }

    /// Opens the Settings panel: one directory walk, no network. The time it
    /// takes is what the selftest bounds.
    pub fn open_settings(&mut self) -> std::time::Duration {
        let started = std::time::Instant::now();
        self.clear_hover();
        if !self.settings.open {
            self.settings = crate::settings::Settings::open(
                &self.net.store,
                self.snapshot.as_deref(),
                self.settings.prefs.clone(),
            );
            self.settings.open = true;
        }
        started.elapsed()
    }

    pub fn close_settings(&mut self) {
        self.settings.open = false;
        self.settings.confirm_clear = false;
    }

    /// The scene the stage shows; framing it sets the first redraw.
    pub fn with_scene(mut self, scene: item::Scene) -> Self {
        self.camera = Some(Camera::framing(scene.min, scene.max));
        // What the loaded set wears, so the tiles name it before any click.
        for (slot, worn) in scene.worn.iter().enumerate() {
            if let Some(worn) = worn
                && self.panel.slots[slot].is_none()
            {
                self.panel.slots[slot] = Some(Entry {
                    hash: worn.hash,
                    name: worn.name.clone(),
                    icon: worn.icon.clone(),
                    ..Entry::default()
                });
            }
        }
        if let Some(shader) = &scene.shader {
            self.panel.shader = Some(Entry {
                hash: shader.hash,
                name: shader.name.clone(),
                icon: shader.icon.clone(),
                ..Entry::default()
            });
        }
        if self.panel.weapon.is_none()
            && let Some(weapon) = &scene.weapon_entry
        {
            self.panel.weapon = Some(Entry {
                hash: weapon.hash,
                name: weapon.name.clone(),
                icon: weapon.icon.clone(),
                ..Entry::default()
            });
        }
        self.scene = Some(scene);
        // The web stands the guardian in its default pose (Relaxed) before
        // any press; so does the stage.
        let preset = self.panel.pose;
        self.choose_pose(preset);
        self.stage_dirty = true;
        self
    }

    /// The icons the panel shows: the slots', the weapon's, the picker's.
    fn icons(&self) -> Vec<String> {
        let mut icons = Vec::new();
        let mut push = |entry: Option<&Entry>| {
            if let Some(icon) = entry.and_then(|entry| entry.icon.clone()) {
                icons.push(icon);
            }
        };
        for slot in 0..panel::SLOTS.len() {
            push(self.panel.ornaments[slot].as_ref());
            push(self.panel.slots[slot].as_ref());
        }
        push(self.panel.weapon.as_ref());
        push(self.panel.shader.as_ref());
        for entry in &self.panel.entries {
            push(Some(entry));
        }
        icons
    }

    /// Downloads the icons the panel will draw, off the UI thread, and
    /// repaints as they land: a tile shows its icon once the store has it.
    fn start_icon_downloads(&mut self, cx: &mut Context<Self>) {
        let wanted: Vec<String> = self
            .icons()
            .into_iter()
            .filter(|icon| !self.icons_asked.contains(icon))
            .collect();
        if wanted.is_empty() {
            return;
        }
        let mut urls = Vec::new();
        for icon in wanted {
            self.icons_asked.insert(icon.clone());
            if let Some(url) = store::icon_url(&self.origin, &icon) {
                urls.push(url);
            }
        }
        if urls.is_empty() {
            return;
        }
        let left = self.icons_pending.clone();
        left.fetch_add(urls.len(), Ordering::SeqCst);
        let net = self.net.clone();
        // Six at a time: a picker's page is a hundred small files, and one
        // thread leaves half of them as letters when the first frame paints.
        let workers = urls.len().min(6);
        let queue = std::sync::Arc::new(std::sync::Mutex::new(urls.into_iter()));
        for _ in 0..workers {
            let net = net.clone();
            let queue = queue.clone();
            let left = left.clone();
            std::thread::spawn(move || {
                loop {
                    let next = queue.lock().ok().and_then(|mut queue| queue.next());
                    let Some(url) = next else {
                        break;
                    };
                    let _ = net.icon_path(&url);
                    left.fetch_sub(1, Ordering::SeqCst);
                }
            });
        }
        cx.spawn(async move |_this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(90))
                    .await;
                let running = _this
                    .update(cx, |this, cx| {
                        cx.notify();
                        this.icons_pending.load(Ordering::SeqCst)
                    })
                    .unwrap_or(0);
                if running == 0 {
                    break;
                }
            }
        })
        .detach();
    }

    /// A key while the search row holds the keyboard: printable characters
    /// edit the filter, backspace removes one, escape lets go, and every
    /// other key is swallowed so the camera never sees it.
    pub fn search_key(&mut self, key: &str) -> bool {
        match key {
            "backspace" => self.backspace(),
            "escape" => self.search_focused = false,
            _ => {
                let mut chars = key.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if !c.is_control() => self.type_char(c),
                    _ => {}
                }
            }
        }
        true
    }

    /// Starts the reload a click asked for on its own thread: the click
    /// returns at once, the rail shows `loading…`, and `poll_reload` installs
    /// the scene when the thread is done. `None` when nothing was owed.
    pub fn begin_reload(&mut self) -> Option<String> {
        if self.loading.is_some() {
            return None;
        }
        let outfit = self.take_reload()?;
        let key = SceneKey::of(&outfit);
        if let Some(scene) = self.cache.take(&key) {
            let started = std::time::Instant::now();
            self.install(scene);
            return Some(format!("cached, {} µs", started.elapsed().as_micros()));
        }
        self.cache.misses += 1;
        let (sender, receiver) = std::sync::mpsc::channel();
        let started = std::time::Instant::now();
        std::thread::spawn(move || {
            let result = item::load(
                &outfit.class,
                outfit.shader.unwrap_or(0),
                item::ORIGIN,
                &outfit.items,
                true,
                None,
                true,
                true,
                false,
            )
            .map_err(|error| error.to_string());
            let _ = sender.send(result);
        });
        self.loading = Some((receiver, started));
        self.status = "loading…".to_owned();
        Some("loading…".to_owned())
    }

    /// Whether a load is in flight, as the rail shows it.
    #[must_use]
    pub fn is_loading(&self) -> bool {
        self.loading.is_some()
    }

    /// Installs the scene the thread loaded, when it has landed. Returns
    /// the status line once, and `None` while still loading or idle.
    pub fn poll_reload(&mut self) -> Option<String> {
        let (receiver, started) = self.loading.as_ref()?;
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.loading = None;
                return Some("reload failed: the loader stopped".to_owned());
            }
        };
        let elapsed = started.elapsed().as_secs_f32();
        self.loading = None;
        match result {
            Ok(scene) => {
                let name = scene.name.clone();
                let key = SceneKey::of(&self.panel.outfit());
                self.cache.insert(key, &scene);
                self.install(scene);
                self.status.clear();
                Some(format!("{name} in {elapsed:.1} s"))
            }
            Err(error) => Some(format!("reload failed after {elapsed:.1} s: {error}")),
        }
    }

    /// Polls the load and the icons until they land, then repaints: the
    /// click handlers start this so the shell never sits on a finished load.
    fn watch(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(60))
                    .await;
                let idle = this
                    .update(cx, |this, cx| {
                        let landed = this.poll_reload();
                        if let Some(status) = landed {
                            this.status = status;
                        }
                        this.start_icon_downloads(cx);
                        cx.notify();
                        !this.is_loading()
                    })
                    .unwrap_or(true);
                if idle {
                    break;
                }
            }
        })
        .detach();
    }

    /// The reload a click asked for, loaded here and now: the UI thread
    /// blocks for the load. `None` when nothing was owed or the load failed.
    pub fn start_reload(&mut self) -> Option<String> {
        let outfit = self.take_reload()?;
        let started = std::time::Instant::now();
        detail!("ui: reload blocked the UI for the load");
        let scene = match item::load(
            &outfit.class,
            outfit.shader.unwrap_or(0),
            item::ORIGIN,
            &outfit.items,
            true,
            None,
            true,
            true,
            false,
        ) {
            Ok(scene) => scene,
            Err(error) => return Some(format!("reload failed: {error}")),
        };
        let name = scene.name.clone();
        self.camera = Some(Camera::framing(scene.min, scene.max));
        self.scene = Some(scene);
        self.stages.clear();
        self.image = None;
        self.stage_dirty = true;
        Some(format!(
            "{name} in {:.1} s (blocking)",
            started.elapsed().as_secs_f32()
        ))
    }

    /// Installs a scene the same way a load does: the camera frames it, the
    /// stage's device data is dropped, the image cleared, a frame owed.
    pub fn install(&mut self, mut scene: item::Scene) {
        self.camera = Some(Camera::framing(scene.min, scene.max));
        scene.pose.clone_from(&self.pose);
        if self.clip.is_some() {
            scene.clip.clone_from(&self.clip);
        }
        self.scene = Some(scene);
        self.stages.clear();
        self.image = None;
        self.stage_dirty = true;
    }

    // ---- the pose tab: a preset, or a clip playing ----

    /// The pose the stage stands in, as the viewer takes it.
    fn angles_pose(angles: &PoseAngles) -> Option<viewer::Pose> {
        let joints: Vec<viewer::Joint> = angles
            .bones()
            .map(|(bone, degrees)| viewer::Joint {
                bone: bone.to_owned(),
                degrees,
            })
            .collect();
        (!joints.is_empty()).then_some(viewer::Pose { joints })
    }

    /// The joints whose markers the web always shows: everything but the
    /// fingers, their bundle and the weapon grip.
    fn marker_joints() -> Vec<JointId> {
        JointId::all()
            .into_iter()
            .filter(|joint| {
                let label = joint.label();
                !label.contains("finger") && !label.contains("Thumb") && !label.contains("grip")
            })
            .collect()
    }

    /// Where every marker stands in the model, for the current angles.
    fn rebuild_joints(&mut self) {
        self.joint_points.clear();
        let Some(scene) = &self.scene else {
            return;
        };
        let Some(skeleton) = &scene.skeleton else {
            return;
        };
        let Some(pose) = Self::angles_pose(&self.joint_angles) else {
            return;
        };
        let rig = viewer::Rig::new(skeleton, &pose);
        for joint in Self::marker_joints() {
            if let Some(index) = skeleton.index(&joint.marker_bone()) {
                self.joint_points.push((joint, rig.position(index)));
            }
        }
    }

    /// The stage's rect in window pixels: the joint dots live inside it.
    pub fn set_stage_geometry(&mut self, origin: (f32, f32), size: (f32, f32)) {
        self.stage_origin = origin;
        self.stage_size = size;
    }

    /// Where a joint's marker is on the stage, in stage pixels.
    #[must_use]
    pub fn joint_point(&self, joint: JointId) -> Option<(f32, f32)> {
        let camera = self.camera?;
        let point = self
            .joint_points
            .iter()
            .find(|(known, _)| *known == joint)?
            .1;
        let aspect = self.stage_size.0 / self.stage_size.1.max(1.0);
        let at = camera.project(point, aspect)?;
        Some((at[0] * self.stage_size.0, at[1] * self.stage_size.1))
    }

    /// The joint whose 44 px touch target holds `local`.
    #[must_use]
    pub fn joint_under(&self, local: (f32, f32)) -> Option<JointId> {
        Self::marker_joints()
            .into_iter()
            .filter_map(|joint| {
                let point = self.joint_point(joint)?;
                let distance = (point.0 - local.0).powi(2) + (point.1 - local.1).powi(2);
                (distance <= 22.0 * 22.0).then_some((distance, joint))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, joint)| joint)
    }

    /// Turns `joint` by a pointer delta, in degrees: horizontal on the
    /// rest pose's first axis, vertical on the second. Only that joint's.
    pub fn drag_joint(&mut self, joint: JointId, dx: f32, dy: f32) {
        let mut angles = self.joint_angles.get(joint);
        angles[0] += dx * 0.6;
        angles[1] += dy * 0.6;
        self.joint_angles.turn(joint, angles, false);
        self.pose = Self::angles_pose(&self.joint_angles);
        if let Some(scene) = &mut self.scene {
            scene.pose.clone_from(&self.pose);
        }
        for (_, stage) in &mut self.stages {
            stage.set_pose(self.pose.clone());
        }
        self.rebuild_joints();
        self.stage_dirty = true;
    }

    /// The camera's yaw, for the test that an orbit still works.
    #[must_use]
    pub fn camera_yaw(&self) -> Option<f32> {
        self.camera.map(|camera| camera.yaw)
    }

    /// The angles of a joint, as a test reads them.
    #[must_use]
    pub fn joint_angles_of(&self, joint: JointId) -> [f32; 3] {
        self.joint_angles.get(joint)
    }

    /// The capture harness's joint: the weapon arm's elbow, turned.
    pub fn demo_joint(&mut self) {
        let joint = JointId::default_choice();
        self.joint_drag = Some(joint);
        self.drag_joint(joint, 18.0, 6.0);
    }

    /// A press on a pose tile: the stage stands in the pose, the animation
    /// stops, and a frame is owed.
    pub fn choose_pose(&mut self, preset: dfl_types::pose::Preset) {
        self.panel.pose = preset;
        self.panel.animation = None;
        self.panel.playing = false;
        self.playing = false;
        self.clip = None;
        self.clip_time = 0.0;
        self.joint_angles = PoseAngles::preset(preset);
        self.pose = Self::angles_pose(&self.joint_angles);
        self.rebuild_joints();
        if let Some(scene) = &mut self.scene {
            scene.pose.clone_from(&self.pose);
            scene.clip = None;
        }
        for (_, stage) in &mut self.stages {
            stage.set_pose(self.pose.clone());
            stage.set_clip(None);
        }
        self.stage_dirty = true;
    }

    /// A press on an animation tile: the clip plays over the skeleton. The
    /// clip is fetched on its own thread the first time, the tile shows
    /// selected meanwhile.
    pub fn choose_animation(&mut self, animation: dfl_types::motion::Animation) {
        self.panel.animation = Some(animation);
        self.panel.playing = true;
        self.playing = true;
        self.pose = None;
        self.clip_time = 0.0;
        self.joint_drag = None;
        if let Some(scene) = &mut self.scene {
            scene.pose = None;
        }
        for (_, stage) in &mut self.stages {
            stage.set_pose(None);
        }
        self.stage_dirty = true;
        if self.clip_loading.is_some() {
            return;
        }
        let origin = self.origin.clone();
        let clip = animation.clip().to_owned();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender
                .send(item::load_animation(&origin, &clip).map_err(|error| error.to_string()));
        });
        self.clip_loading = Some((receiver, std::time::Instant::now()));
    }

    /// Play/pause of the chosen animation.
    pub fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
        self.panel.playing = playing && self.panel.animation.is_some();
        if self.panel.playing {
            self.stage_dirty = true;
        }
    }

    /// The animation clock: seconds into the clip, a frame owed while it
    /// runs.
    pub fn advance(&mut self, dt: f32) {
        if self.panel.animation.is_some() && self.panel.playing && self.clip.is_some() {
            self.clip_time += dt;
            self.stage_dirty = true;
        }
    }

    /// Whether the stage has an animation to play.
    #[must_use]
    pub fn animating(&self) -> bool {
        self.panel.animation.is_some()
    }

    /// Installs a clip the loader fetched. Returns whether it landed.
    pub fn poll_animation(&mut self) -> bool {
        let Some((receiver, started)) = &self.clip_loading else {
            return false;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.clip_loading = None;
                self.status = "animation failed: the loader stopped".to_owned();
                return true;
            }
        };
        let elapsed = started.elapsed().as_secs_f32();
        self.clip_loading = None;
        match result {
            Ok((skeleton, clip)) => {
                if let Some(scene) = &mut self.scene {
                    scene.skeleton = Some(skeleton.clone());
                    scene.clip = Some(clip.clone());
                    scene.pose = None;
                }
                for (_, stage) in &mut self.stages {
                    stage.set_skeleton(Some(skeleton.clone()));
                    stage.set_clip(Some(clip.clone()));
                }
                self.clip = Some(clip);
                self.clip_time = 0.0;
                self.stage_dirty = true;
                self.status = format!("animation in {elapsed:.1} s");
                true
            }
            Err(error) => {
                self.panel.animation = None;
                self.panel.playing = false;
                self.playing = false;
                self.status = format!("animation failed after {elapsed:.1} s: {error}");
                true
            }
        }
    }

    // ---- the picker's details line ----

    /// The detail of the entry `hash`, from the cache, or a request in
    /// flight. `/api/items/{hash}` is one small JSON, through the store.
    fn ensure_detail(&mut self, hash: u32) {
        if self.details.contains_key(&hash)
            || self
                .detail_loading
                .as_ref()
                .is_some_and(|(_, at)| *at == hash)
        {
            return;
        }
        let origin = self.origin.clone();
        let net = self.net.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = match runtime {
                Ok(runtime) => runtime
                    .block_on(net.text(&format!("{origin}/api/items/{hash}")))
                    .map_err(|error| error.to_string())
                    .and_then(|text| {
                        serde_json::from_str::<DetailDocument>(&text)
                            .map_err(|error| error.to_string())
                    })
                    .map(|document| panel::Detail {
                        hash,
                        name: document.name,
                        kind: document.kind,
                        slot: document.slot,
                        season: document.season,
                        source: document.source,
                        owned: None,
                    }),
                Err(error) => Err(error.to_string()),
            };
            let _ = sender.send(result);
        });
        self.detail_loading = Some((receiver, hash));
    }

    /// Installs a detail the loader fetched.
    fn poll_detail(&mut self) -> bool {
        let Some((receiver, _)) = &self.detail_loading else {
            return false;
        };
        match receiver.try_recv() {
            Ok(Ok(detail)) => {
                self.details.insert(detail.hash, detail);
                self.detail_loading = None;
                true
            }
            Ok(Err(error)) => {
                detail!("ui: item detail failed: {error}");
                self.detail_loading = None;
                true
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => false,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.detail_loading = None;
                true
            }
        }
    }

    /// The hash the target holds now.
    fn current_hash(&self, target: Target) -> Option<u32> {
        match (target.slot, target.kind) {
            (Some(slot), Kind::Armor) => self.panel.slots[slot].as_ref().map(|e| e.hash),
            (Some(slot), Kind::Ornament) => self.panel.worn(slot).map(|e| e.hash),
            (Some(_), Kind::Shader) | (None, Kind::Shader) => {
                self.panel.shader.as_ref().map(|e| e.hash)
            }
            (None, Kind::Weapon) => self.panel.weapon.as_ref().map(|e| e.hash),
            (Some(_), Kind::Weapon) | (None, Kind::Armor) | (None, Kind::Ornament) => None,
        }
    }

    // ---- the hover cards ----

    /// The hovered item's hash.
    #[must_use]
    pub fn hover_hash(&self) -> Option<u32> {
        self.hover.as_ref().map(|entry| entry.hash)
    }

    /// The window size the hover card is clamped inside.
    pub fn set_window_size(&mut self, size: (f32, f32)) {
        self.window_size = size;
    }

    /// Points the hover card at `entry` at `at` (window pixels). Returns
    /// whether anything changed, so a mouse move inside one tile does not
    /// repaint.
    pub fn hover_entry_at(&mut self, entry: Entry, at: (f32, f32)) -> bool {
        if self.hover_locked {
            return false;
        }
        let moved = (self.hover_at.0 - at.0).abs() >= 2.0 || (self.hover_at.1 - at.1).abs() >= 2.0;
        let changed = self.hover.as_ref().map(|shown| shown.hash) != Some(entry.hash) || moved;
        if changed {
            self.ensure_detail(entry.hash);
            self.hover = Some(entry);
            self.hover_at = at;
        }
        changed
    }

    /// Drops the card when the pointer leaves the tile whose hash it shows.
    pub fn leave_hover(&mut self, hash: u32) -> bool {
        if self.hover_hash() == Some(hash) && !self.hover_locked {
            self.hover = None;
            return true;
        }
        false
    }

    pub fn clear_hover(&mut self) {
        self.hover = None;
        self.hover_locked = false;
    }

    /// The card's top-left: beside the cursor (never under it) and inside
    /// the window, so the tile still gets the click.
    #[must_use]
    pub fn hover_rect(at: (f32, f32), window: (f32, f32), card: (f32, f32)) -> (f32, f32) {
        let gap = tokens::INSET_LG;
        let mut x = at.0 + gap;
        if x + card.0 > window.0 - gap {
            x = at.0 - card.0 - gap;
        }
        let mut y = at.1 + gap;
        if y + card.1 > window.1 - gap {
            y = at.1 - card.1 - gap;
        }
        (
            x.clamp(gap, (window.0 - card.0 - gap).max(gap)),
            y.clamp(gap, (window.1 - card.1 - gap).max(gap)),
        )
    }

    /// The capture harness's hover: the picker's first tile, its card open.
    pub fn demo_hover(&mut self, at: (f32, f32)) {
        let entry = self.panel.shader.clone().or_else(|| {
            self.panel
                .filtered_entries()
                .first()
                .map(|entry| (*entry).clone())
        });
        if let Some(entry) = entry {
            eprintln!(
                "demo {} at {at:?} shader {:?}",
                entry.name,
                self.panel.shader.as_ref().map(|e| &e.name)
            );
            self.hover_entry_at(entry, at);
            self.hover_locked = true;
        } else {
            eprintln!(
                "demo: no entry, shader {:?}",
                self.panel.shader.as_ref().map(|e| &e.name)
            );
        }
    }

    /// The floating card: icon, name, kind/slot, season, source, the
    /// shader's palette and the owned state. No handlers, and never placed
    /// under the cursor, so a click still lands on the tile.
    fn hover_card(&self) -> gpui::AnyElement {
        let Some(entry) = &self.hover else {
            return div().hidden().into_any_element();
        };
        let detail = self.details.get(&entry.hash);
        let mut kind = detail.map_or_else(
            || "Item".to_owned(),
            |detail| {
                let mut kind = detail.kind.clone();
                if let Some(first) = kind.get_mut(0..1) {
                    first.make_ascii_uppercase();
                }
                match detail.slot.as_deref() {
                    Some(slot) => format!("{kind} {slot}"),
                    None => kind,
                }
            },
        );
        if kind == "Item"
            && let Some(slot) = self
                .panel
                .picker
                .and_then(|target| target.slot)
                .map(|slot| panel::SLOTS[slot])
        {
            kind = format!(
                "{} {}",
                self.panel.picker.map_or("", |t| t.kind.label()),
                slot
            );
        }
        let season = detail.and_then(|detail| detail.season).map_or_else(
            || "Season unknown".to_owned(),
            |season| format!("Season {season}"),
        );
        let source = detail
            .and_then(|detail| detail.source.clone())
            .or_else(|| entry.source.clone())
            .unwrap_or_else(|| "Source unknown".to_owned());
        let owned = detail.and_then(|detail| detail.owned).map_or_else(
            || "Owned: not checked".to_owned(),
            |owned| {
                if owned {
                    "Owned".to_owned()
                } else {
                    "Not owned".to_owned()
                }
            },
        );
        let card = (
            tokens::COL_W - 2.0 * tokens::PANEL_PAD,
            tokens::COL_W * 0.82,
        );
        let (x, y) = Self::hover_rect(self.hover_at, self.window_size, card);
        eprintln!(
            "hover card at {x:.0},{y:.0} from {:?} window {:?}",
            self.hover_at, self.window_size
        );
        let icon = entry.icon.as_deref().and_then(|icon| self.icon_path(icon));
        let icon = match icon {
            Some(path) => img(path)
                .w(px(tokens::TILE_BIG))
                .h(px(tokens::TILE_BIG))
                .rounded(px(tokens::TILE_RADIUS))
                .into_any_element(),
            None => div()
                .w(px(tokens::TILE_BIG))
                .h(px(tokens::TILE_BIG))
                .rounded(px(tokens::TILE_RADIUS))
                .bg(tokens::PLATE_RAISED)
                .into_any_element(),
        };
        let mut body = div()
            .id("hover-card")
            .absolute()
            .left(px(x))
            .top(px(y))
            .flex()
            .flex_col()
            .gap(px(tokens::INSET_SM))
            .p(px(tokens::PANEL_PAD))
            .w(px(card.0))
            .rounded(px(tokens::FLY_RADIUS))
            .border_1()
            .border_color(tokens::BORDER_STRONG)
            .bg(tokens::FLY_BG)
            .shadow(vec![
                gpui::BoxShadow::new(
                    px(0.0),
                    px(tokens::SHADOW_3_Y),
                    tokens::SHADOW_3_COLOR.into(),
                )
                .blur_radius(px(tokens::SHADOW_3_BLUR)),
            ])
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(tokens::INSET_MD))
                    .child(icon)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(tokens::CARD_NAME_FS))
                                    .font_weight(tokens::weight(tokens::CARD_NAME_WEIGHT))
                                    .font_family(tokens::FONT_DISPLAY)
                                    .line_clamp(2)
                                    .child(entry.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(tokens::FS_XS))
                                    .text_color(tokens::TEXT_3)
                                    .child(kind),
                            )
                            .child(
                                div()
                                    .text_size(px(tokens::FS_XS))
                                    .text_color(tokens::TEXT_2)
                                    .child(format!("{season} · {source}")),
                            ),
                    ),
            );
        if let Some(palette) = &entry.palette {
            let rows = [
                ("Plate", &palette.plate),
                ("Cloth", &palette.cloth),
                ("Suit", &palette.suit),
            ];
            let mut swatches = div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .text_size(px(tokens::FS_XS))
                .text_color(tokens::TEXT_3);
            for (label, tints) in rows {
                let mut row = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(tokens::INSET_SM))
                    .child(div().w(px(tokens::CARD_LINE_LABEL_W)).child(label));
                for tint in tints.iter() {
                    row = row.child(
                        div()
                            .w(px(tokens::H_SM * 0.7))
                            .h(px(tokens::H_SM * 0.7))
                            .rounded(px(tokens::RADIUS_MD))
                            .border_1()
                            .border_color(tokens::BORDER_STRONG)
                            .bg(tokens::hex(tint)),
                    );
                }
                swatches = swatches.child(row);
            }
            body = body.child(swatches);
        }
        body.child(
            div()
                .text_size(px(tokens::FS_XS))
                .text_color(tokens::TEXT_3)
                .child(owned),
        )
        .child(
            div()
                .text_size(px(tokens::FS_XS))
                .text_color(tokens::TEXT_3)
                .child("Save needs a Bungie sign-in"),
        )
        .into_any_element()
    }

    // ---- the settings panel ----

    /// "Check for updates": the catalog refresh on its own thread.
    pub fn start_check(&mut self) {
        let offline = self.net.store.offline();
        self.settings
            .start_check(&self.origin, &self.panel.class, offline);
    }

    /// "Download all": every shader, armor and ornament hash the snapshot
    /// has for this class.
    pub fn start_download_all(&mut self) {
        let Some(snapshot) = &self.snapshot else {
            self.settings.notice = "no catalog snapshot: check for updates first".to_owned();
            return;
        };
        let hashes = crate::settings::Settings::walk(snapshot, &self.panel.class);
        if hashes.is_empty() {
            self.settings.notice = "the snapshot is another class's: check for updates".to_owned();
            return;
        }
        self.settings.notice.clear();
        self.settings
            .start_download(self.net.clone(), self.origin.clone(), hashes);
    }

    /// Picks up a finished job or check, a landed clip and a detail.
    /// Returns whether the snapshot on disk changed.
    pub fn poll_workers(&mut self) -> bool {
        let refreshed = self.settings.poll(&self.net.store);
        if refreshed {
            self.snapshot = crate::catalog::Snapshot::load(self.net.store.dir()).map(Arc::new);
            self.settings = crate::settings::Settings::open(
                &self.net.store,
                self.snapshot.as_deref(),
                self.settings.prefs.clone(),
            );
            self.settings.open = true;
        }
        self.poll_animation();
        self.poll_detail();
        refreshed
    }

    /// Deletes the store's files after the confirmation.
    pub fn clear_cache(&mut self) {
        self.settings.clear_cache(&self.net.store);
    }

    /// The cache's hits and misses, and what it keeps.
    #[must_use]
    pub fn cache_stats(&self) -> (u32, u32, usize) {
        (self.cache.hits, self.cache.misses, self.cache.len())
    }

    /// The image the stage element would draw at `size`: one render and
    /// one swizzle, the same bytes the element receives.
    pub fn stage_image(&mut self, size: [u32; 2]) -> Option<Arc<RenderImage>> {
        self.frame_for(size)
    }

    /// The panel the shell drives, replaced when a reload lands.
    #[allow(
        dead_code,
        reason = "the reload's landing point; wired with the handlers"
    )]
    pub fn replace_panel(&mut self, panel: Panel) {
        self.panel = panel;
        self.stage_dirty = true;
    }

    // ---- the interactions, as plain methods: the GPUI handlers delegate ----

    /// A drag over the stage: the camera orbits, the stage owes a frame.
    pub fn drag(&mut self, dx: f32, dy: f32) {
        if let Some(camera) = self.camera.as_mut() {
            camera.orbit(dx, dy);
            self.stage_dirty = true;
        }
    }

    /// A drag begins: the stage renders at half resolution from here.
    pub fn begin_drag(&mut self) {
        self.dragging = true;
        self.last_point = None;
        self.stage_dirty = true;
    }

    /// The drag ends: the release's full-resolution frame is owed.
    pub fn end_drag(&mut self) {
        self.dragging = false;
        self.last_point = None;
        self.stage_dirty = true;
    }

    /// The size the last stage frame rendered at.
    #[must_use]
    pub fn last_frame_size(&self) -> [u32; 2] {
        self.last_frame_size
    }

    /// A wheel over the stage: the camera's distance.
    pub fn wheel(&mut self, delta: f32) {
        if let Some(camera) = self.camera.as_mut() {
            camera.zoom(delta);
            self.stage_dirty = true;
        }
    }

    /// A key on the stage: `r` resets the camera, `space` the rotation,
    /// escape closes the picker and the New menu.
    pub fn key(&mut self, key: &str) -> bool {
        match key {
            "r" | "R" => {
                if let Some(camera) = self.camera.as_mut() {
                    camera.reset();
                    self.stage_dirty = true;
                }
                true
            }
            " " | "space" => {
                self.auto_rotate = !self.auto_rotate;
                true
            }
            "escape" => {
                self.clear_hover();
                if self.settings.open {
                    self.close_settings();
                }
                self.panel.close();
                self.new_open = false;
                true
            }
            _ => false,
        }
    }

    /// A class row: a reload when the class changed.
    pub fn click_class(&mut self, index: usize) -> bool {
        let class = ["titan", "hunter", "warlock"][index.min(2)];
        if !self.panel.set_class(class) {
            return false;
        }
        self.panel.slots = std::array::from_fn(|_| None);
        self.panel.ornaments = std::array::from_fn(|_| None);
        self.request_reload();
        true
    }

    /// A tile: opens its picker (or closes the one open), and the caller
    /// fetches the list the picker asks for.
    pub fn click_tile(&mut self, target: Target) -> Option<String> {
        if !self.panel.open(target) {
            return None;
        }
        Some(target.query(&self.panel.class))
    }

    /// Opens a picker from the snapshot, with no async round: the harness
    /// flags' entry point. Returns whether the snapshot had its list.
    pub fn show_picker(&mut self, target: Target) -> bool {
        self.panel.open(target);
        let entries = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.entries_for(target, &self.panel.class));
        match entries {
            Some(entries) => {
                let len = entries.len();
                self.panel.set_page(entries, Some((1, len as u64)));
                if let Some(hash) = self.current_hash(target) {
                    self.ensure_detail(hash);
                }
                true
            }
            None => false,
        }
    }

    /// The entries the caller fetched for the open picker; the pick's
    /// details line asks the catalog once.
    pub fn set_picker(&mut self, entries: Vec<Entry>) {
        self.panel.set_entries(entries);
        if let Some(target) = self.panel.picker
            && let Some(hash) = self.current_hash(target)
        {
            self.ensure_detail(hash);
        }
    }

    /// A slot row: the slot's armor list opens; the caller fetches it.
    pub fn click_slot(&mut self, index: usize) -> Option<usize> {
        if index >= panel::SLOTS.len() {
            return None;
        }
        self.panel.open_slot(index, Vec::new());
        Some(index)
    }

    /// The entries the caller fetched for the open slot.
    pub fn set_entries(&mut self, index: usize, entries: Vec<Entry>) {
        self.panel.open_slot(index, entries);
    }

    /// An entry in the picker: worn or equipped, one reload.
    pub fn click_entry(&mut self, index: usize) -> bool {
        let Some(entry) = self.panel.entries.get(index).map(|entry| entry.hash) else {
            return false;
        };
        if self.panel.choose(entry).is_none() {
            return false;
        }
        self.ensure_detail(entry);
        self.request_reload();
        self.panel.close();
        true
    }

    /// The random look over the caller's lists: one entry per slot, one
    /// shader for all, and exactly one reload.
    pub fn click_random(&mut self, lists: [Vec<Entry>; 5], seed: u64) -> bool {
        let outfit = self.panel.random_look(lists, seed);
        if outfit.items.is_empty() {
            return false;
        }
        self.request_reload();
        true
    }

    /// A printable key into the filter: the camera is not touched.
    pub fn type_char(&mut self, c: char) {
        if !c.is_control() {
            let mut filter = self.panel.filter.clone();
            filter.push(c);
            self.panel.set_filter(&filter);
        }
    }

    /// Backspace in the filter.
    pub fn backspace(&mut self) {
        let mut filter = self.panel.filter.clone();
        filter.pop();
        self.panel.set_filter(&filter);
    }

    /// A reload is owed to the caller: the outfit, counted.
    fn request_reload(&mut self) {
        self.pending = Some(self.panel.outfit());
        self.reloads += 1;
        self.stage_dirty = true;
    }

    /// Reloads what the panel wears now, as a click on another outfit
    /// does: the cache answers the second ask for the same look.
    pub fn reload_current(&mut self) -> Option<String> {
        self.request_reload();
        self.begin_reload()
    }

    /// The reload the rail asked for, taken once.
    pub fn take_reload(&mut self) -> Option<panel::Outfit> {
        self.pending.take()
    }

    /// How many reloads the rail has asked for.
    #[must_use]
    pub fn reloads(&self) -> u32 {
        self.reloads
    }

    /// The stage's pixels rebuilt for `size`: one render, one swizzle to the
    /// BGRA `RenderImage` GPUI takes. `None` where unbuilt or broken.
    fn frame_for(&mut self, size: [u32; 2]) -> Option<Arc<RenderImage>> {
        let camera = self.camera?;
        // While a drag runs the stage renders at half the resolution: a
        // quarter of the pixels, the same picture, and the release's full
        // frame is the one that stays. The element stretches either size.
        let preview = if self.dragging {
            [(size[0] / 2).max(1), (size[1] / 2).max(1)]
        } else {
            size
        };
        let (pose, clip, clip_time) = (self.pose.clone(), self.clip.clone(), self.clip_time);
        if let Some(stage) = self.stage_for(preview) {
            stage.set_pose(pose.clone());
            stage.set_clip(clip.clone());
        }
        let owed = self.take_stage_redraw();
        if !owed && self.image.is_some() {
            return self.image.clone();
        }
        let started = std::time::Instant::now();
        let (width, height) = (preview[0], preview[1]);
        self.last_frame_size = preview;
        let stage = self.stage_for(preview)?;
        let mut pixels = match stage.read(&camera, clip_time) {
            Ok(pixels) => pixels,
            Err(error) => {
                detail!("ui: stage read failed: {error}");
                return self.image.clone();
            }
        };
        // BGRA in place: GPUI's frames are `b`, `g`, `r`, `a`, and the
        // readback is already `a`-last RGBA, so the two ends swap and the
        // buffer is handed over without a second allocation or copy.
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let buffer = image::RgbaImage::from_raw(width, height, pixels)?;
        let render = RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)]);
        detail!("ui: stage {width}x{height} in {:?}", started.elapsed());
        self.image = Some(Arc::new(render));
        self.image.clone()
    }

    /// The stage at `size`, from the cache; a new size builds one and the
    /// oldest of the three goes.
    fn stage_for(&mut self, size: [u32; 2]) -> Option<&mut StageView> {
        if let Some(at) = self.stages.iter().position(|(known, _)| *known == size) {
            let entry = self.stages.remove(at);
            self.stages.push(entry);
            return self.stages.last_mut().map(|(_, stage)| stage);
        }
        let stage = StageView::new(self.scene.as_ref()?, size).ok()?;
        if self.stages.len() >= 3 {
            self.stages.remove(0);
        }
        self.stages.push((size, stage));
        self.stage_dirty = true;
        self.stages.last_mut().map(|(_, stage)| stage)
    }

    /// The rects the shell lays out with.
    #[must_use]
    pub fn rects(&self, width: f32, height: f32) -> Layout {
        panel::layout(width, height, self.panel.collapsed)
    }

    /// Whether a stage render is owed, and clears it: the bridge's counter.
    pub fn take_stage_redraw(&mut self) -> bool {
        let owed = std::mem::take(&mut self.stage_dirty);
        if owed {
            self.redraws.set(self.redraws.get() + 1);
        }
        owed
    }

    /// The stage renders asked for so far.
    #[must_use]
    pub fn redraws(&self) -> u32 {
        self.redraws.get()
    }

    /// The store's path for an icon, once it is on disk.
    fn icon_path(&self, icon: &str) -> Option<PathBuf> {
        let url = store::icon_url(&self.origin, icon)?;
        let path = self.net.store.path(&url);
        path.exists().then_some(path)
    }

    // ---- the elements ----

    /// The Account chip: the web's signed-out chip, which opens Settings
    /// here (the web has no settings surface). A ring and the accent mark
    /// the chip while the panel is open.
    fn account(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let open = self.settings.open;
        div()
            .id("account")
            .flex()
            .items_center()
            .h(px(tokens::HEADER_ITEM_H))
            .px(px(tokens::ACCOUNT_PAD_X))
            .rounded(px(tokens::RADIUS_MD))
            .border_1()
            .border_color(if open { tokens::ACCENT } else { tokens::LINE })
            .text_size(px(tokens::ACCOUNT_FS))
            .text_color(if open { tokens::TEXT } else { tokens::TEXT_2 })
            .cursor_pointer()
            .hover(|style| style.bg(tokens::WASH_HOVER).text_color(tokens::TEXT))
            .child("Account")
            .on_click(cx.listener(|this, _event, _window, cx| {
                if this.settings.open {
                    this.close_settings();
                } else {
                    let _ = this.open_settings();
                }
                cx.notify();
            }))
    }

    /// The site header: the brand, the pages, the account.
    fn header(&self, layout: &Layout, cx: &mut Context<Self>) -> gpui::Div {
        // `identity/brand`: a 20 px accent mark, 8 from the name, at 19/600.
        let mark = div()
            .flex()
            .items_center()
            .justify_center()
            .w(px(tokens::BRAND_MARK))
            .h(px(tokens::BRAND_MARK))
            .rounded(px(tokens::BRAND_MARK / 5.0))
            .bg(tokens::ACCENT)
            .child(
                div()
                    .w(px(tokens::BRAND_MARK / 2.0))
                    .h(px(tokens::BRAND_MARK / 2.0))
                    .bg(tokens::HEADER_BG),
            );
        let brand = div()
            .flex()
            .items_center()
            .gap(px(tokens::INSET_SM))
            .mr(px(20.0))
            .h_full()
            .text_size(px(tokens::BRAND_NAME_FS))
            .font_weight(tokens::weight(tokens::BRAND_NAME_WEIGHT))
            .text_color(tokens::TEXT)
            .font_family(tokens::FONT_DISPLAY)
            .child(mark)
            .child("Destiny Fashion Lab");
        let link = |label: &'static str, current: bool| {
            let mut link = div()
                .relative()
                .flex()
                .items_center()
                .h(px(tokens::HEADER_LINK_H))
                .px(px(tokens::HEADER_LINK_PAD_X))
                .rounded(px(tokens::HEADER_LINK_RADIUS))
                .text_size(px(tokens::HEADER_LINK_FS))
                .font_weight(tokens::weight(tokens::HEADER_LINK_WEIGHT))
                .text_color(if current {
                    tokens::TEXT
                } else {
                    tokens::TEXT_2
                });
            if !current {
                link = link.hover(|style| style.bg(tokens::WASH_HOVER).text_color(tokens::TEXT));
            }
            link.child(label)
        };
        // The web marks the current page with `box-shadow: inset 0 -2px 0
        // accent`: a 2 px bar on the link's own bottom edge, its full width.
        let current_mark = |label: &'static str| {
            link(label, true)
                .border_b(px(tokens::HEADER_MARK_H))
                .border_color(tokens::ACCENT)
        };
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(layout.header_h))
            .px(px(tokens::EDITOR_PAD_X))
            .bg(tokens::HEADER_BG)
            .child(brand);
        if layout.wide {
            header
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .ml(px(20.0))
                        .child(current_mark("Editor"))
                        .child(link("Gallery", false))
                        .child(link("Changelog", false)),
                )
                .child(self.account(cx))
        } else {
            // The phone: the pages fold behind a Menu button, as the web's
            // header does under 760 px; the Account chip stays.
            header.child(
                div()
                    .ml_auto()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(tokens::INSET_SM))
                    .child(self.account(cx))
                    .child(
                        Self::action("Menu", false, true)
                            .on_click(cx.listener(|_this, _event, _window, _cx| {})),
                    ),
            )
        }
    }

    /// A pill button, as `ActionButton` draws one.
    fn action(label: &'static str, primary: bool, enabled: bool) -> gpui::Stateful<gpui::Div> {
        let mut button = div()
            .id(label)
            .flex()
            .items_center()
            .justify_center()
            .h(px(tokens::ACTION_H))
            .px(px(tokens::ACTION_PAD_X))
            .rounded(px(tokens::ACTION_RADIUS))
            .text_size(px(tokens::ACTION_FS))
            .font_weight(tokens::weight(tokens::ACTION_WEIGHT))
            .child(label);
        button = if primary {
            button.bg(tokens::ACCENT).text_color(tokens::INK)
        } else {
            button
                .bg(tokens::ACTION_BG)
                .border_1()
                .border_color(tokens::ACTION_LINE)
                .text_color(tokens::TEXT)
                .hover(|style| style.bg(tokens::ACTION_HOVER))
        };
        if !enabled {
            // `button:disabled { opacity: .45 }`: a disabled primary keeps
            // the accent, at 45%.
            button = button.opacity(0.45);
        }
        button
    }

    /// A segmented control: the pill track of `Segmented`.
    fn segmented(
        &self,
        options: &[(&'static str, bool)],
        cx: &mut Context<Self>,
        on: impl Fn(&mut Self, usize, &mut Context<Self>) + 'static,
    ) -> gpui::Div {
        let on = std::sync::Arc::new(on);
        let mut row = div()
            .flex()
            .flex_row()
            .p(px(tokens::CHOICE_PAD))
            .gap(px(tokens::CHOICE_GAP))
            .rounded(px(tokens::CHOICE_RADIUS))
            .border_1()
            .border_color(tokens::LINE)
            .bg(tokens::CHOICE_BG);
        for (index, (label, selected)) in options.iter().copied().enumerate() {
            let mut button = div()
                .id(("choice", index))
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .h(px(tokens::CHOICE_H))
                .px(px(tokens::CHOICE_PAD_X))
                .rounded(px(tokens::CHOICE_RADIUS))
                .text_size(px(tokens::CHOICE_FS))
                .font_weight(tokens::weight(tokens::CHOICE_WEIGHT))
                .cursor_pointer()
                .child(label);
            button = if selected {
                button
                    .bg(tokens::CHOICE_SEL_BG)
                    .text_color(tokens::CHOICE_SEL_TEXT)
            } else {
                button
                    .text_color(tokens::TEXT_2)
                    .hover(|style| style.text_color(tokens::TEXT))
            };
            let on = on.clone();
            row = row.child(
                button.on_click(cx.listener(move |this, _event, _window, cx| {
                    on(this, index, cx);
                    cx.notify();
                })),
            );
        }
        row
    }

    /// An item tile: the icon in a square, the selected one ringed.
    fn tile(
        &self,
        entry: Option<&Entry>,
        size: f32,
        radius: f32,
        selected: bool,
        caption: Option<&str>,
    ) -> gpui::Div {
        let icon = entry.and_then(|entry| entry.icon.as_deref());
        let path = icon.and_then(|icon| self.icon_path(icon));
        let inner = div()
            .flex()
            .items_center()
            .justify_center()
            .w(px(size))
            .h(px(size))
            .rounded(px(radius))
            .bg(tokens::TILE_BG)
            .border_1()
            .border_color(if selected {
                tokens::ACCENT
            } else {
                tokens::TILE_LINE
            })
            .overflow_hidden()
            .hover(|style| style.border_color(tokens::TILE_LINE_HOVER))
            .child(if let Some(path) = path {
                img(path).w(px(size)).h(px(size)).into_any_element()
            } else {
                // Not a letter: an empty raised tile until the icon lands.
                div()
                    .size_full()
                    .bg(tokens::PLATE_RAISED)
                    .into_any_element()
            });
        let square = if selected {
            div()
                .p(px(tokens::TILE_SEL_RING_W))
                .rounded(px(radius + tokens::TILE_SEL_RING_W))
                .bg(tokens::TILE_SEL_RING)
                .child(inner)
        } else {
            div().child(inner)
        };
        match caption {
            Some(caption) => div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(tokens::CARD_MINI_GAP))
                .child(square)
                .child(
                    div()
                        .w(px(size))
                        .h(px(tokens::TILE_NAME_FS * 1.3))
                        .text_size(px(tokens::TILE_NAME_FS))
                        .line_height(px(tokens::TILE_NAME_FS * 1.3))
                        .text_color(tokens::TEXT_2)
                        .text_ellipsis()
                        .child(caption.to_owned()),
                ),
            None => square,
        }
    }

    /// One armor slot's card: the piece, its ornament and its shader.
    fn slot_card(&self, slot: usize, collapsed: bool, cx: &mut Context<Self>) -> gpui::AnyElement {
        let piece = self.panel.slots[slot].as_ref();
        let ornament = self.panel.ornaments[slot].as_ref();
        let worn = ornament.or(piece);
        let dressed = ornament.is_some();
        let active = self
            .panel
            .picker
            .is_some_and(|target| target.slot == Some(slot));
        let shader = self.panel.shader_name();
        let label = dfl_types::outfit::Slot::ALL[slot].label();

        let big = self.tile(worn, tokens::TILE_BIG, tokens::TILE_RADIUS, active, None);
        let big_target = Target {
            slot: Some(slot),
            kind: Kind::Ornament,
        };
        let big = div()
            .id(("tile-big", slot))
            .cursor_pointer()
            .child(big)
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.open(big_target, cx);
                cx.notify();
            }));

        let hover_entry = worn.cloned();
        let mut card = div()
            .id(("card", slot))
            .flex()
            .flex_col()
            .h_full()
            .gap(px(tokens::CARD_GAP_Y))
            .p(px(tokens::CARD_PAD))
            .rounded(px(tokens::CARD_RADIUS))
            .border_1()
            .border_color(if active {
                tokens::CARD_ACTIVE_LINE
            } else {
                tokens::LINE
            })
            .bg(if active {
                tokens::CARD_ACTIVE_BG
            } else {
                tokens::PLATE
            })
            .hover(|style| style.border_color(tokens::BORDER_STRONG));
        if let Some(entry) = hover_entry {
            let hash = entry.hash;
            card = card
                .on_mouse_move(cx.listener(
                    move |this, event: &gpui::MouseMoveEvent, _window, cx| {
                        let at = (event.position.x.into(), event.position.y.into());
                        if this.hover_entry_at(entry.clone(), at) {
                            cx.notify();
                        }
                    },
                ))
                .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                    if !*hovered && this.leave_hover(hash) {
                        cx.notify();
                    }
                }));
        }
        if collapsed {
            card = card.items_center();
            return card.child(big).into_any_element();
        }
        let meta = div()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(2.0))
            .min_w_0()
            .child(
                div()
                    .text_size(px(tokens::CARD_LABEL_FS))
                    .text_color(tokens::TEXT_3)
                    .child(label),
            )
            .child(
                div()
                    .text_size(px(tokens::CARD_NAME_FS))
                    .font_weight(tokens::weight(tokens::CARD_NAME_WEIGHT))
                    .font_family(tokens::FONT_DISPLAY)
                    .line_height(px(tokens::CARD_NAME_FS * tokens::CARD_NAME_LH))
                    .line_clamp(2)
                    .child(worn.map_or("—".to_owned(), |entry| entry.name.clone())),
            );
        let ornament_target = Target {
            slot: Some(slot),
            kind: Kind::Ornament,
        };
        let shader_target = Target {
            slot: Some(slot),
            kind: Kind::Shader,
        };
        let mini_ornament = self
            .tile(
                ornament.or(piece),
                tokens::TILE_MINI,
                tokens::TILE_RADIUS_MINI,
                false,
                None,
            )
            .id(("tile-ornament", slot))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.open(ornament_target, cx);
                cx.notify();
            }));
        let mini_shader = self
            .tile(
                self.panel.shader.as_ref(),
                tokens::TILE_MINI,
                tokens::TILE_RADIUS_MINI,
                false,
                None,
            )
            .id(("tile-shader", slot))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.open(shader_target, cx);
                cx.notify();
            }));
        let line = |label: &'static str, value: String| {
            div()
                .flex()
                .flex_row()
                .child(
                    div()
                        .w(px(tokens::CARD_LINE_LABEL_W))
                        .text_size(px(tokens::CARD_LINE_FS))
                        .line_height(px(tokens::CARD_LINE_H))
                        .text_color(tokens::TEXT_3)
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(tokens::CARD_LINE_FS))
                        .line_height(px(tokens::CARD_LINE_H))
                        .text_color(tokens::TEXT)
                        .text_ellipsis()
                        .child(value),
                )
        };
        let (first_label, first_value) = if dressed {
            (
                "Armor",
                piece.map_or("—".to_owned(), |entry| entry.name.clone()),
            )
        } else {
            ("Ornament", "Default".to_owned())
        };
        card.child(
            div()
                .flex()
                .flex_row()
                .gap(px(tokens::CARD_GAP_X))
                .child(big)
                .child(div().flex_1().min_w_0().child(meta)),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(tokens::CARD_GAP_X))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(tokens::CARD_MINI_GAP))
                        .w(px(tokens::TILE_BIG))
                        .child(mini_ornament)
                        .child(mini_shader),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .child(line(first_label, first_value))
                        .child(line("Shader", shader)),
                ),
        )
        .into_any_element()
    }

    /// A column's heading: its name, and the button that folds it.
    fn column_head(&self, label: &'static str, column: usize, cx: &mut Context<Self>) -> gpui::Div {
        let collapsed = self.panel.collapsed[column];
        let head = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(tokens::COL_HEAD_H))
            .w_full()
            .px(px(2.0));

        let title = div()
            .text_size(px(tokens::COL_HEAD_FS))
            .font_weight(tokens::weight(tokens::COL_HEAD_WEIGHT))
            .text_color(tokens::TEXT_3)
            .child(label);
        let toggle = div()
            .id(("fold", column))
            .flex()
            .items_center()
            .justify_center()
            .w(px(tokens::COL_TOGGLE))
            .h(px(tokens::COL_TOGGLE))
            .rounded_full()
            .border_1()
            .border_color(tokens::LINE)
            .text_size(px(tokens::COL_HEAD_FS))
            .text_color(tokens::TEXT_2)
            .cursor_pointer()
            .hover(|style| style.bg(tokens::WASH_HOVER).text_color(tokens::TEXT))
            .child(if collapsed == (column == 0) { "<" } else { ">" })
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.panel.collapsed[column] = !this.panel.collapsed[column];
                cx.notify();
            }));
        if collapsed {
            head.items_center().child(toggle)
        } else {
            head.child(title).child(toggle)
        }
    }

    /// The left column: the five armor cards, its heading and its toggle.
    fn armor_column(&self, layout: &Layout, cx: &mut Context<Self>) -> gpui::Div {
        let collapsed = self.panel.collapsed[0] && layout.wide;
        let (top, bottom) = layout.columns_y;
        let cards_h = (bottom - top - tokens::COL_HEAD_H - tokens::COL_GAP).max(tokens::COL_HEAD_H);
        let mut cards = div()
            .id("armor-cards")
            .flex()
            .flex_col()
            .gap(px(tokens::COL_GAP))
            .min_h_0()
            .h(px(cards_h))
            .flex_1()
            .overflow_y_scroll();
        for slot in 0..panel::SLOTS.len() {
            let card = self.slot_card(slot, collapsed, cx);
            cards = cards.child(if layout.wide {
                div()
                    .flex_1()
                    .max_h(px(tokens::CARD_MAX_H))
                    .child(card)
                    .into_any_element()
            } else {
                div().child(card).into_any_element()
            });
        }
        div()
            .flex()
            .flex_col()
            .gap(px(tokens::COL_GAP))
            .w(px(layout.left.width()))
            .child(self.column_head("Armor", 0, cx))
            .child(cards)
    }

    /// The right column: the outfit panel, its heading and its toggle.
    fn outfit_column(&self, layout: &Layout, cx: &mut Context<Self>) -> gpui::Div {
        let width = layout.right.width();
        let collapsed = self.panel.collapsed[1] && layout.wide;
        let (top, bottom) = layout.columns_y;
        let column = div()
            .flex()
            .flex_col()
            .gap(px(tokens::COL_GAP))
            .w(px(width))
            .h(px((bottom - top).max(tokens::COL_HEAD_H)));
        if collapsed {
            return column.child(self.column_head("Outfit", 1, cx));
        }
        let tabs: Vec<(&'static str, bool)> = Tab::ALL
            .iter()
            .map(|tab| (tab.label(), *tab == self.panel.tab))
            .collect();
        let segmented = self.segmented(&tabs, cx, |this, index, _cx| {
            this.panel.tab = Tab::ALL[index.min(Tab::ALL.len() - 1)];
        });
        let content = match self.panel.tab {
            Tab::Outfit => self.weapon_card(cx).into_any_element(),
            Tab::Pose => self.pose_panel(cx),
        };
        let panel = div()
            .flex()
            .flex_col()
            .gap(px(tokens::PANEL_GAP))
            .p(px(tokens::PANEL_PAD))
            .rounded(px(tokens::PANEL_RADIUS))
            .border_1()
            .border_color(tokens::LINE)
            .bg(tokens::PLATE)
            .flex_1()
            .min_h_0()
            .child(segmented)
            .child(content);
        column.child(self.column_head("Outfit", 1, cx)).child(panel)
    }

    /// The weapon in hand and its shader, the Outfit tab's card.
    fn weapon_card(&self, cx: &mut Context<Self>) -> gpui::Div {
        let shader = self.panel.shader_name();
        let active = self
            .panel
            .picker
            .is_some_and(|target| target.slot.is_none());
        let weapon = self.panel.weapon.as_ref();
        let big = self.tile(weapon, tokens::TILE_BIG, tokens::TILE_RADIUS, active, None);
        let target = Target {
            slot: None,
            kind: Kind::Weapon,
        };
        let big = div()
            .id("weapon-tile")
            .cursor_pointer()
            .child(big)
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.open(target, cx);
                cx.notify();
            }));
        let shader_target = Target {
            slot: None,
            kind: Kind::Shader,
        };
        let mini = self
            .tile(
                self.panel.shader.as_ref(),
                tokens::TILE_MINI,
                tokens::TILE_RADIUS_MINI,
                false,
                None,
            )
            .id("weapon-shader")
            .cursor_pointer()
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.open(shader_target, cx);
                cx.notify();
            }));
        div()
            .flex()
            .flex_col()
            .gap(px(tokens::CARD_GAP_Y))
            .p(px(tokens::CARD_PAD))
            .rounded(px(tokens::CARD_RADIUS))
            .border_1()
            .border_color(if active {
                tokens::CARD_ACTIVE_LINE
            } else {
                tokens::LINE
            })
            .bg(if active {
                tokens::CARD_ACTIVE_BG
            } else {
                tokens::PLATE
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(tokens::CARD_GAP_X))
                    .child(big)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(tokens::CARD_LABEL_FS))
                                    .text_color(tokens::TEXT_3)
                                    .child("Weapon"),
                            )
                            .child(
                                div()
                                    .text_size(px(tokens::CARD_NAME_FS))
                                    .font_weight(tokens::weight(tokens::CARD_NAME_WEIGHT))
                                    .font_family(tokens::FONT_DISPLAY)
                                    .line_clamp(2)
                                    .child(
                                        weapon.map_or("—".to_owned(), |entry| entry.name.clone()),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(tokens::CARD_GAP_X))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(tokens::CARD_MINI_GAP))
                            .w(px(tokens::TILE_BIG))
                            .child(mini),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_1()
                            .min_w_0()
                            .justify_center()
                            .child(
                                div()
                                    .w(px(tokens::CARD_LINE_LABEL_W))
                                    .text_size(px(tokens::CARD_LINE_FS))
                                    .line_height(px(tokens::CARD_LINE_H))
                                    .text_color(tokens::TEXT_3)
                                    .child("Shader"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(tokens::CARD_LINE_FS))
                                    .line_height(px(tokens::CARD_LINE_H))
                                    .text_color(tokens::TEXT)
                                    .text_ellipsis()
                                    .child(shader),
                            ),
                    ),
            )
    }

    /// The stick figure of a pose or animation, rasterised once.
    fn glyph(&self, key: &'static str) -> Arc<RenderImage> {
        if let Some(image) = self.glyphs.borrow().get(key) {
            return image.clone();
        }
        let image = crate::glyph::image(key);
        self.glyphs.borrow_mut().insert(key, image.clone());
        image
    }

    /// The Pose tab: the ready-made poses as tiles, the play control and
    /// every animation the web lists, gestures then dances. A press poses
    /// the stage or plays a clip; the list scrolls in the column.
    fn pose_panel(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let width = ((tokens::COL_W
            - 2.0 * (tokens::PANEL_PAD + tokens::HAIRLINE)
            - 2.0 * tokens::TILES_GAP)
            / 3.0)
            .max(tokens::TILES_MIN)
            - tokens::HAIRLINE;
        let tile = |id: (&'static str, usize),
                    label: &'static str,
                    key: &'static str,
                    selected: bool,
                    playing: bool| {
            let mut tile = div()
                .id(id)
                .flex()
                .flex_col()
                .items_center()
                .gap(px(tokens::POSE_GAP))
                .w(px(width))
                .py(px(tokens::POSE_PAD_Y))
                .rounded(px(tokens::POSE_RADIUS))
                .border_1()
                .border_color(if selected {
                    tokens::ACCENT
                } else {
                    tokens::TILE_LINE
                })
                .bg(tokens::TILE_BG)
                .cursor_pointer()
                .text_size(px(tokens::TILE_NAME_FS))
                .text_color(if selected {
                    tokens::TEXT
                } else {
                    tokens::TEXT_2
                })
                .hover(|style| style.border_color(tokens::TILE_LINE_HOVER))
                .child(
                    img(self.glyph(key))
                        .w(px(tokens::FS_XL * 1.75))
                        .h(px(tokens::FS_XL * 2.4))
                        .opacity(if selected { 1.0 } else { 0.72 }),
                )
                .child(if playing {
                    format!("{label} ▶")
                } else {
                    label.to_owned()
                });
            if selected {
                tile = tile.bg(tokens::PLATE_ACTIVE);
            }
            tile
        };
        let mut poses = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tokens::TILES_GAP));
        for (index, preset) in dfl_types::pose::Preset::ALL.into_iter().enumerate() {
            let label = preset.label();
            let selected = self.panel.pose == preset && self.panel.animation.is_none();
            poses = poses.child(
                tile(("pose", index), label, preset.key(), selected, false).on_click(cx.listener(
                    move |this, _event, _window, cx| {
                        this.choose_pose(preset);
                        cx.notify();
                    },
                )),
            );
        }
        let playing = self.panel.playing;
        let play = Self::action(
            if playing { "Pause" } else { "Play" },
            false,
            self.panel.animation.is_some(),
        )
        .on_click(cx.listener(|this, _event, _window, cx| {
            let playing = !this.panel.playing;
            this.set_playing(playing);
            if playing {
                Self::run_clock(cx);
            }
            cx.notify();
        }));
        let mut emotes = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tokens::TILES_GAP));
        let mut dances = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tokens::TILES_GAP));
        for (index, animation) in dfl_types::motion::Animation::ALL.into_iter().enumerate() {
            let label = animation.label();
            let selected = self.panel.animation == Some(animation);
            let playing = selected && self.panel.playing;
            let cell = tile(
                ("animation", index),
                label,
                animation.id(),
                selected,
                playing,
            )
            .on_click(cx.listener(move |this, _event, _window, cx| {
                if this.panel.animation == Some(animation) {
                    let playing = !this.panel.playing;
                    this.set_playing(playing);
                    if playing {
                        Self::run_clock(cx);
                    }
                } else {
                    this.choose_animation(animation);
                    Self::run_clock(cx);
                    Self::watch_workers(cx);
                }
                cx.notify();
            }));
            if animation.is_dance() {
                dances = dances.child(cell);
            } else {
                emotes = emotes.child(cell);
            }
        }
        let section = |label: &'static str| {
            div()
                .text_size(px(tokens::SECTION_FS))
                .font_weight(tokens::weight(tokens::SECTION_WEIGHT))
                .text_color(tokens::TEXT_3)
                .mt(px(tokens::TILE_PANEL_GAP))
                .child(label)
        };
        div()
            .id("pose-scroll")
            .flex()
            .flex_col()
            .gap(px(tokens::TILE_PANEL_GAP))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(section("POSES"))
            .child(poses)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .mt(px(tokens::TILE_PANEL_GAP))
                    .child(section("ANIMATIONS"))
                    .child(play),
            )
            .child(
                div()
                    .text_size(px(tokens::FS_XS))
                    .text_color(tokens::TEXT_3)
                    .child(if self.clip_loading.is_some() {
                        "loading the clip…"
                    } else if self.panel.animation.is_some() {
                        "a clip plays over the pose"
                    } else {
                        "press a tile; the stage moves"
                    }),
            )
            .child(section("EMOTES"))
            .child(emotes)
            .child(section("DANCES"))
            .child(dances)
            .into_any_element()
    }

    /// Another page of the open picker: the same query, the next `page`.
    fn load_more(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.panel.open_target() else {
            return;
        };
        let query = format!(
            "{}&page={}",
            target.query(&self.panel.class),
            self.panel.page + 2
        );
        let origin = self.origin.clone();
        let queue = std::sync::Arc::new(std::sync::Mutex::new(None));
        let writer = queue.clone();
        std::thread::spawn(move || {
            let page = panel::fetch_page(&origin, &query);
            if let Ok(mut slot) = writer.lock() {
                *slot = Some(page);
            }
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
                let landed = queue.lock().ok().and_then(|mut slot| slot.take());
                let Some((entries, totals)) = landed else {
                    continue;
                };
                this.update(cx, |this, cx| {
                    this.panel.append(entries);
                    this.panel.totals = totals;
                    this.start_icon_downloads(cx);
                    cx.notify();
                })
                .ok();
                break;
            }
        })
        .detach();
        cx.notify();
    }

    /// Opens a picker and fetches its list off the UI thread.
    fn open(&mut self, target: Target, cx: &mut Context<Self>) {
        let Some(query) = self.click_tile(target) else {
            cx.notify();
            return;
        };
        // The snapshot answers first: no network, no wait.
        if let Some(entries) = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.entries_for(target, &self.panel.class))
            .filter(|entries| !entries.is_empty())
        {
            let started = std::time::Instant::now();
            let count = entries.len();
            self.set_picker(entries);
            detail!(
                "ui: picker {count} entries from the snapshot in {:?}",
                started.elapsed()
            );
            self.start_icon_downloads(cx);
            cx.notify();
            return;
        }
        let origin = self.origin.clone();
        let queue = std::sync::Arc::new(std::sync::Mutex::new(None));
        let writer = queue.clone();
        std::thread::spawn(move || {
            let page = panel::fetch_page(&origin, &query);
            if let Ok(mut slot) = writer.lock() {
                *slot = Some(page);
            }
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
                let landed = queue.lock().ok().and_then(|mut slot| slot.take());
                let Some((entries, totals)) = landed else {
                    continue;
                };
                this.update(cx, |this, cx| {
                    this.panel.set_page(entries, totals);
                    if let Some(target) = this.panel.picker
                        && let Some(hash) = this.current_hash(target)
                    {
                        this.ensure_detail(hash);
                    }
                    this.start_icon_downloads(cx);
                    cx.notify();
                })
                .ok();
                break;
            }
        })
        .detach();
        if let Some(hash) = self.current_hash(target) {
            self.ensure_detail(hash);
            if !self.details.contains_key(&hash) {
                self.details.insert(
                    hash,
                    panel::Detail {
                        hash,
                        name: self
                            .panel
                            .entries
                            .iter()
                            .find(|entry| entry.hash == hash)
                            .map_or_else(String::new, |entry| entry.name.clone()),
                        kind: target.kind.label().to_owned(),
                        slot: target.slot.map(|slot| panel::SLOTS[slot].to_owned()),
                        season: None,
                        source: None,
                        owned: None,
                    },
                );
            }
        }
        cx.notify();
    }

    /// The stage: the canvas, the floating bar and the status line.
    fn stage(
        &self,
        frame: Option<Arc<RenderImage>>,
        width: f32,
        height: f32,
        focus: &FocusHandle,
        picker: Option<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let mut stage = div()
            .id("stage")
            .flex_1()
            .min_w_0()
            .h(px(height))
            .relative()
            .rounded(px(tokens::STAGE_RADIUS))
            .border_1()
            .border_color(tokens::LINE)
            .bg(tokens::STAGE_BG)
            .overflow_hidden()
            .track_focus(focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, _window, _cx| {
                    let local = (
                        f32::from(event.position.x) - this.stage_origin.0,
                        f32::from(event.position.y) - this.stage_origin.1,
                    );
                    this.joint_drag = if this.panel.animation.is_none() {
                        this.joint_under(local)
                    } else {
                        None
                    };
                    this.dragging = true;
                    this.last_point = Some(event.position);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _event: &gpui::MouseUpEvent, _window, cx| {
                    this.dragging = false;
                    this.joint_drag = None;
                    this.last_point = None;
                    // The drag rendered at half resolution: the release
                    // refines it at the stage's own size.
                    this.stage_dirty = true;
                    cx.notify();
                }),
            )
            .on_mouse_move(
                cx.listener(|this, event: &gpui::MouseMoveEvent, _window, cx| {
                    if this.dragging {
                        if let Some(last) = this.last_point {
                            let dx: f32 = (event.position.x - last.x).into();
                            let dy: f32 = (event.position.y - last.y).into();
                            if let Some(joint) = this.joint_drag {
                                this.drag_joint(joint, dx, dy);
                            } else {
                                this.drag(dx * 0.01, dy * 0.01);
                            }
                            cx.notify();
                        }
                        this.last_point = Some(event.position);
                    }
                }),
            )
            .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, _window, cx| {
                let delta: f32 = event.delta.pixel_delta(px(1.0)).y.into();
                this.wheel(delta * 0.01);
                cx.notify();
            }))
            .on_key_down(
                cx.listener(|this, event: &gpui::KeyDownEvent, _window, cx| {
                    let consumed = if this.search_focused {
                        this.search_key(&event.keystroke.key)
                    } else {
                        this.key(&event.keystroke.key)
                    };
                    if consumed {
                        cx.notify();
                    }
                }),
            );
        if let Some(frame) = frame {
            stage = stage.child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .bottom(px(0.0))
                    .child(img(frame).w_full().h_full()),
            );
        }
        if self.panel.tab == Tab::Pose
            && self.panel.animation.is_none()
            && let Some(camera) = self.camera
        {
            let mut handles = div();
            for (joint, point) in &self.joint_points {
                let Some(at) = camera.project(*point, width / height.max(1.0)) else {
                    continue;
                };
                let (x, y) = (at[0] * width, at[1] * height);
                let active = self.joint_drag == Some(*joint);
                handles = handles.child(
                    div()
                        .absolute()
                        .left(px(x - 7.0))
                        .top(px(y - 7.0))
                        .w(px(14.0))
                        .h(px(14.0))
                        .rounded_full()
                        .border_1()
                        .border_color(tokens::INK)
                        .bg(if active {
                            tokens::ACCENT
                        } else {
                            tokens::TEXT_2
                        })
                        .opacity(0.9),
                );
            }
            stage = stage.child(handles);
        }
        let stage = stage.child(self.floating_bar(cx)).child(
            div()
                .absolute()
                .left(px(tokens::STAGE_STATUS_INSET_X))
                .bottom(px(tokens::STAGE_STATUS_INSET_Y))
                .text_size(px(tokens::STAGE_STATUS_FS))
                .text_color(tokens::TEXT_2)
                .child(if self.status.is_empty() {
                    self.panel.status()
                } else {
                    self.status.clone()
                }),
        );
        match picker {
            Some(picker) => stage.child(picker).into_any_element(),
            None => stage.into_any_element(),
        }
    }

    /// The bar over the canvas: New outfit, Random look, Share, Save.
    fn floating_bar(&self, cx: &mut Context<Self>) -> gpui::Div {
        let new_open = self.new_open;
        let new = Self::action("New outfit", false, true).on_click(cx.listener(
            |this, _event, _window, cx| {
                this.new_open = !this.new_open;
                cx.notify();
            },
        ));
        let random = Self::action("Random look", false, true).on_click(cx.listener(
            |this, _event, _window, cx| {
                let class = this.panel.class.clone();
                let origin = this.origin.clone();
                let close = std::sync::Arc::new(std::sync::Mutex::new(false));
                let flag = close.clone();
                let slots = std::sync::Arc::new(std::sync::Mutex::new(std::array::from_fn::<
                    Option<Vec<Entry>>,
                    5,
                    _,
                >(|_| None)));
                let lists = slots.clone();
                std::thread::spawn(move || {
                    for slot in 0..panel::SLOTS.len() {
                        let query = format!(
                            "kind=armor&class={class}&slot={}&page_size=100&exotic=false",
                            panel::SLOTS[slot]
                        );
                        let entries = panel::fetch(&origin, &query);
                        if let Ok(mut lists) = lists.lock() {
                            lists[slot] = Some(entries);
                        }
                    }
                    if let Ok(mut done) = flag.lock() {
                        *done = true;
                    }
                });
                cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(40))
                            .await;
                        let done = close.lock().is_ok_and(|done| *done);
                        if !done {
                            continue;
                        }
                        let mut taken: [Vec<Entry>; 5] = std::array::from_fn(|_| Vec::new());
                        if let Ok(mut lists) = slots.lock() {
                            for (slot, list) in lists.iter_mut().enumerate() {
                                taken[slot] = list.take().unwrap_or_default();
                            }
                        }
                        this.update(cx, |this, cx| {
                            let seed = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map_or(7, |d| u64::from(d.subsec_nanos()) | 1);
                            if this.click_random(taken, seed) {
                                if let Some(status) = this.begin_reload() {
                                    this.status = status;
                                }
                                Self::watch(cx);
                            }
                            this.start_icon_downloads(cx);
                            cx.notify();
                        })
                        .ok();
                        break;
                    }
                })
                .detach();
                cx.notify();
            },
        ));
        let share_open = self.share_open;
        let share = Self::action("Share", share_open, true).on_click(cx.listener(
            |this, _event, _window, cx| {
                this.share_open = !this.share_open;
                cx.notify();
            },
        ));
        let share_menu = if share_open {
            Some(self.share_menu(cx))
        } else {
            None
        };
        let save = Self::action("Save", true, false);
        let phone = self.phone_now;
        div()
            .absolute()
            .top(px(tokens::FLOAT_TOP))
            .left(px(tokens::FLOAT_INSET))
            .right(px(tokens::FLOAT_INSET))
            .flex()
            .flex_row()
            .items_start()
            .gap(px(tokens::FLOAT_GAP))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(tokens::FLOAT_GAP))
                    .child(new)
                    .child(if new_open {
                        div()
                            .absolute()
                            .top(px(tokens::ACTION_H + tokens::FLOAT_GAP))
                            .left(px(0.0))
                            .child(self.new_menu(cx))
                            .into_any_element()
                    } else {
                        div().hidden().into_any_element()
                    }),
            )
            .child(if phone {
                // The phone bar keeps the two actions a phone can do; Save
                // needs a sign-in and Share stays one tap away.
                div()
                    .ml_auto()
                    .flex()
                    .flex_row()
                    .gap(px(tokens::FLOAT_GAP))
                    .child(random)
                    .into_any_element()
            } else {
                div()
                    .ml_auto()
                    .relative()
                    .flex()
                    .flex_row()
                    .gap(px(tokens::FLOAT_GAP))
                    .child(random)
                    .child(share)
                    .child(save)
                    .child(if let Some(menu) = share_menu {
                        div()
                            .absolute()
                            .top(px(tokens::ACTION_H + tokens::FLOAT_GAP))
                            .right(px(0.0))
                            .child(menu)
                            .into_any_element()
                    } else {
                        div().hidden().into_any_element()
                    })
                    .into_any_element()
            })
    }

    /// The Share menu: the link, the sites the web posts it to, and the
    /// site's own "Wear in game" page (this build has no Bungie account to
    /// change gear with, so it is a link).
    fn share_menu(&self, cx: &mut Context<Self>) -> gpui::Div {
        let link = self.share_link();
        let sites = share_links(&link, "Destiny Fashion Lab");
        let copy = Self::action("Copy link", true, true).on_click(cx.listener(
            |this, _event, _window, cx| {
                let link = this.share_link();
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(link.clone()));
                this.status = format!("link copied: {link}");
                this.share_open = false;
                cx.notify();
            },
        ));
        let mut sites_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tokens::INSET_SM));
        for site in sites {
            let (label, href) = (site.label, site.href);
            sites_row = sites_row.child(Self::action(label, false, true).on_click(cx.listener(
                move |this, _event, _window, cx| {
                    cx.open_url(&href);
                    this.share_open = false;
                    cx.notify();
                },
            )));
        }
        let wear = {
            let href = link.clone();
            Self::action("Wear in game", false, true).on_click(cx.listener(
                move |this, _event, _window, cx| {
                    cx.open_url(&href);
                    this.status = "Wear in game opens on the site: sign in there".to_owned();
                    this.share_open = false;
                    cx.notify();
                },
            ))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(tokens::FLY_GAP))
            .p(px(tokens::PANEL_PAD))
            .w(px(tokens::COL_W - 2.0 * tokens::PANEL_PAD))
            .rounded(px(tokens::FLY_RADIUS))
            .border_1()
            .border_color(tokens::BORDER_STRONG)
            .bg(tokens::PLATE_RAISED)
            .child(
                div()
                    .text_size(px(tokens::FS_XS))
                    .text_color(tokens::TEXT_3)
                    .text_ellipsis()
                    .child(link),
            )
            .child(copy)
            .child(sites_row)
            .child(wear)
    }

    /// The New outfit menu: the class, then Start.
    fn new_menu(&self, cx: &mut Context<Self>) -> gpui::Div {
        let options: Vec<(&'static str, bool)> = dfl_types::outfit::Class::ALL
            .iter()
            .map(|class| (class.label(), class.as_str() == self.panel.class))
            .collect();
        let segmented = self.segmented(&options, cx, |this, index, _cx| {
            let class = dfl_types::outfit::Class::ALL[index.min(2)].as_str();
            this.panel.set_class(class);
        });
        div()
            .flex()
            .flex_col()
            .gap(px(tokens::FLY_GAP))
            .p(px(tokens::PANEL_PAD))
            .w(px(tokens::COL_W - 2.0 * tokens::PANEL_PAD))
            .rounded(px(tokens::FLY_RADIUS))
            .border_1()
            .border_color(tokens::BORDER_STRONG)
            .bg(tokens::PLATE_RAISED)
            .child(segmented)
            .child(Self::action("Start", true, true).on_click(cx.listener(
                |this, _event, _window, cx| {
                    let index = dfl_types::outfit::Class::ALL
                        .iter()
                        .position(|class| class.as_str() == this.panel.class)
                        .unwrap_or(0);
                    if this.click_class(index) {
                        if let Some(status) = this.begin_reload() {
                            this.status = status;
                        }
                        Self::watch(cx);
                    }
                    this.new_open = false;
                    cx.notify();
                },
            )))
    }

    /// The picker: a plate beside the stage's top, with its tabs, its search,
    /// its filters and the results as tiles.
    fn picker(
        &self,
        target: Target,
        stage_w: f32,
        search: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let width = tokens::FLY_W.min(stage_w - 2.0 * tokens::FLY_INSET);
        let kinds: Vec<Kind> = match target.slot {
            Some(_) => vec![Kind::Armor, Kind::Ornament, Kind::Shader],
            None => vec![Kind::Weapon, Kind::Shader],
        };
        let options: Vec<(&'static str, bool)> = kinds
            .iter()
            .map(|kind| (kind.label(), *kind == target.kind))
            .collect();
        let slot = target.slot;
        let tabs = self.segmented(&options, cx, move |this, index, cx| {
            if let Some(kind) = kinds.get(index).copied() {
                this.open(Target { slot, kind }, cx);
            }
        });
        let close = div()
            .id("fly-close")
            .flex()
            .items_center()
            .justify_center()
            .w(px(tokens::FLY_TOOL))
            .h(px(tokens::FLY_TOOL))
            .rounded_full()
            .border_1()
            .border_color(tokens::LINE)
            .text_color(tokens::TEXT_2)
            .cursor_pointer()
            .hover(|style| style.bg(tokens::WASH_HOVER).text_color(tokens::TEXT))
            .child("×")
            .on_click(cx.listener(|this, _event, _window, cx| {
                this.panel.close();
                cx.notify();
            }));
        let title = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(px(tokens::FLY_TITLE_FS))
                    .font_weight(tokens::weight(tokens::FLY_TITLE_WEIGHT))
                    .font_family(tokens::FONT_DISPLAY)
                    .child(target.title()),
            )
            .child(
                div()
                    .text_size(px(tokens::FLY_SUB_FS))
                    .text_color(tokens::TEXT_3)
                    .text_ellipsis()
                    .child(format!("Equipped: {}", self.equipped(target))),
            );
        let filter = self.panel.filter.clone();
        let search_row = div()
            .id("search")
            .flex()
            .flex_row()
            .items_center()
            .gap(px(tokens::INSET_SM))
            .h(px(tokens::H_MD))
            .px(px(tokens::INSET_MD))
            .rounded(px(tokens::RADIUS_MD))
            .border_1()
            .border_color(if self.search_focused {
                tokens::ACCENT
            } else {
                tokens::LINE
            })
            .bg(tokens::PLATE)
            .cursor_pointer()
            .track_focus(search)
            .child(
                div()
                    .text_size(px(tokens::FS_MD))
                    .text_color(tokens::TEXT_3)
                    .child("⌕"),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(px(tokens::FS_MD))
                    .text_color(if filter.is_empty() {
                        tokens::TEXT_3
                    } else {
                        tokens::TEXT
                    })
                    .child(if filter.is_empty() {
                        "Search".to_owned()
                    } else {
                        format!("{filter}▏")
                    }),
            )
            .when(!filter.is_empty(), |row| {
                row.child(Self::action("Clear", false, true).on_click(cx.listener(
                    |this, _event, _window, cx| {
                        this.panel.set_filter("");
                        cx.notify();
                    },
                )))
            })
            .on_click(cx.listener(|this, _event, window, cx| {
                this.search_focused = true;
                if let Some(handle) = this.search_focus.clone() {
                    window.focus(&handle, cx);
                }
                cx.notify();
            }));
        // The web's SortControl: the order's name, and a button that turns
        // it round. The catalog serves one order per name (by name), so the
        // menu offers the names the app can sort locally.
        let sort_button = Self::action(self.panel.sort.label(), false, true).on_click(cx.listener(
            |this, _event, _window, cx| {
                let at = panel::Sort::ALL
                    .iter()
                    .position(|sort| *sort == this.panel.sort)
                    .unwrap_or(0);
                this.panel.sort = panel::Sort::ALL[(at + 1) % panel::Sort::ALL.len()];
                cx.notify();
            },
        ));
        let reverse = Self::action(
            if self.panel.sort_reversed {
                "Z→A"
            } else {
                "A→Z"
            },
            false,
            true,
        )
        .on_click(cx.listener(|this, _event, _window, cx| {
            this.panel.sort_reversed = !this.panel.sort_reversed;
            cx.notify();
        }));
        let active = self.panel.filters_active();
        let filters = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(tokens::INSET_SM))
            .child(
                Self::action("Filters", active > 0, true).on_click(cx.listener(
                    |this, _event, _window, cx| {
                        this.panel.filters_open = !this.panel.filters_open;
                        cx.notify();
                    },
                )),
            )
            .child(if active > 0 {
                div()
                    .text_size(px(tokens::FS_XS))
                    .text_color(tokens::ACCENT)
                    .child(format!("{active} on"))
                    .into_any_element()
            } else {
                div().hidden().into_any_element()
            })
            .child(
                div()
                    .ml_auto()
                    .text_size(px(tokens::FS_XS))
                    .text_color(tokens::TEXT_3)
                    .child("Sort"),
            )
            .child(sort_button)
            .child(reverse);
        let shader_tab = target.kind == Kind::Shader;
        let filter_menu = if self.panel.filters_open {
            let mut menu = div()
                .flex()
                .flex_col()
                .gap(px(tokens::INSET_SM))
                .p(px(tokens::INSET_MD))
                .rounded(px(tokens::RADIUS_MD))
                .border_1()
                .border_color(tokens::LINE)
                .bg(tokens::PLATE);
            if shader_tab {
                let effect = self.panel.with_effect;
                let mut swatches = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(tokens::INSET_SM));
                for (index, color) in dfl_types::catalog::ShaderColor::ALL.into_iter().enumerate() {
                    let picked = self.panel.colors.contains(&color);
                    swatches = swatches.child(
                        div()
                            .id(("swatch", index))
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(tokens::H_SM))
                            .h(px(tokens::H_SM))
                            .rounded(px(tokens::RADIUS_MD))
                            .border_1()
                            .border_color(if picked {
                                tokens::ACCENT
                            } else {
                                tokens::BORDER_STRONG
                            })
                            .bg(tokens::hex(color.swatch()))
                            .cursor_pointer()
                            .child(if picked {
                                "✓".to_owned()
                            } else {
                                String::new()
                            })
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                this.panel
                                    .toggle_color(dfl_types::catalog::ShaderColor::ALL[index]);
                                cx.notify();
                            })),
                    );
                }
                let with_effect = Self::action("With effect", effect, true).on_click(cx.listener(
                    |this, _event, _window, cx| {
                        this.panel.with_effect = !this.panel.with_effect;
                        cx.notify();
                    },
                ));
                let clear = Self::action("Clear filters", false, active > 0).on_click(cx.listener(
                    |this, _event, _window, cx| {
                        this.panel.clear_filters();
                        cx.notify();
                    },
                ));
                menu = menu
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(tokens::INSET_SM))
                            .child(with_effect)
                            .child(
                                div()
                                    .ml_auto()
                                    .text_size(px(tokens::FS_XS))
                                    .text_color(tokens::TEXT_3)
                                    .child("Colors · up to 2"),
                            )
                            .child(clear),
                    )
                    .child(swatches);
            } else {
                menu = menu.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(tokens::FS_SM))
                                .text_color(tokens::TEXT_2)
                                .child("Owned only"),
                        )
                        .child(
                            div()
                                .text_size(px(tokens::FS_XS))
                                .text_color(tokens::TEXT_3)
                                .child("Needs a Bungie sign-in: not available in this build."),
                        ),
                );
            }
            Some(menu)
        } else {
            None
        };
        let entries = self.panel.filtered_entries();
        let inner = width - 2.0 * (tokens::FLY_PAD + tokens::HAIRLINE);
        let columns = ((inner + tokens::RESULTS_GAP_X)
            / (tokens::RESULTS_MIN + tokens::RESULTS_GAP_X))
            .floor()
            .max(1.0) as usize;
        let column_w =
            (inner - (columns.saturating_sub(1)) as f32 * tokens::RESULTS_GAP_X) / columns as f32;
        let mut grid = div()
            .id("entries")
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tokens::RESULTS_GAP_Y))
            .gap(px(tokens::RESULTS_GAP_X))
            .flex_1()
            .min_h_0()
            .pb(px(tokens::INSET_LG))
            .overflow_y_scroll();
        for (index, entry) in entries.iter().enumerate() {
            let worn = self.equipped(target) == entry.name;
            let tile = self.tile(
                Some(entry),
                column_w,
                tokens::RADIUS_LG,
                worn,
                Some(&entry.name),
            );
            let hovering = (*entry).clone();
            let hover_hash = hovering.hash;
            let tile = div()
                .id(("entry", entry.hash))
                .cursor_pointer()
                .child(tile)
                .on_mouse_move(cx.listener(
                    move |this, event: &gpui::MouseMoveEvent, _window, cx| {
                        let at = (event.position.x.into(), event.position.y.into());
                        if this.hover_entry_at(hovering.clone(), at) {
                            cx.notify();
                        }
                    },
                ))
                .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                    if !*hovered && this.leave_hover(hover_hash) {
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.clear_hover();
                    if this.click_entry(index) {
                        if let Some(status) = this.begin_reload() {
                            this.status = status;
                        }
                        Self::watch(cx);
                    }
                    cx.notify();
                }));
            grid = grid.child(tile);
        }
        // The last page was full and the catalog did not say it was the
        // last: there may be more. A snapshot is complete for its class, so
        // it never offers more; a short page never does either.
        let more = if self.panel.has_more() {
            Self::action("Load more", false, true)
                .on_click(cx.listener(|this, _event, _window, cx| {
                    this.load_more(cx);
                }))
                .into_any_element()
        } else {
            div().hidden().into_any_element()
        };
        let details = self.detail_text(target);
        let count = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .text_size(px(tokens::RESULTS_COUNT_FS))
            .text_color(tokens::TEXT_3)
            .child({
                let total = self
                    .panel
                    .totals
                    .map_or(entries.len() as u64, |(_, items)| items);
                let pages = self.panel.totals.map_or_else(
                    || format!("page {}", self.panel.page + 1),
                    |(pages, _)| {
                        if pages <= 1 {
                            format!("page {}", self.panel.page + 1)
                        } else {
                            format!("page {} of {pages}", self.panel.page + 1)
                        }
                    },
                );
                format!("{total} items · {pages}")
            })
            .child(more);
        div()
            .absolute()
            .top(px(tokens::FLY_TOP))
            .left(px(tokens::FLY_INSET))
            .bottom(px(tokens::FLY_INSET))
            .w(px(width))
            .flex()
            .flex_col()
            .gap(px(tokens::FLY_GAP))
            .p(px(tokens::FLY_PAD))
            .rounded(px(tokens::FLY_RADIUS))
            .border_1()
            .border_color(tokens::BORDER_STRONG)
            .bg(tokens::FLY_BG)
            .shadow(vec![
                gpui::BoxShadow::new(
                    px(0.0),
                    px(tokens::SHADOW_3_Y),
                    tokens::SHADOW_3_COLOR.into(),
                )
                .blur_radius(px(tokens::SHADOW_3_BLUR)),
            ])
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(tokens::INSET_MD))
                    .child(title)
                    .child(close),
            )
            .child(tabs)
            .child(search_row)
            .child(filters)
            .child(match filter_menu {
                Some(menu) => menu,
                None => div().hidden(),
            })
            .child(grid)
            .child(
                div()
                    .text_size(px(tokens::FS_XS))
                    .text_color(tokens::TEXT_3)
                    .text_ellipsis()
                    .child(details),
            )
            .child(count)
    }

    /// Whether the pick's own page has landed in the detail cache.
    #[must_use]
    pub fn has_detail(&self, hash: u32) -> bool {
        self.details
            .get(&hash)
            .is_some_and(|detail| !detail.name.is_empty())
    }

    /// The hash of what a picker target holds: the test's way to ask what
    /// the details line belongs to.
    #[must_use]
    pub fn held_hash(&self, target: Target) -> Option<u32> {
        self.current_hash(target)
    }

    /// The details line under the picker: the slot, the season and where
    /// the pick comes from, from `/api/items/{hash}` once it has landed.
    #[must_use]
    pub fn detail_line(&self, target: Target) -> String {
        self.detail_text(target)
    }

    /// The details line under the picker: the slot, the season and where
    /// the pick comes from, from `/api/items/{hash}` once it has landed.
    fn detail_text(&self, target: Target) -> String {
        let Some(hash) = self.current_hash(target) else {
            return "Nothing picked".to_owned();
        };
        if let Some(detail) = self.details.get(&hash) {
            return format!("{} · {}", detail.line(), "Save needs a Bungie sign-in");
        }
        let name = self
            .panel
            .slots
            .iter()
            .flatten()
            .chain(self.panel.ornaments.iter().flatten())
            .chain(self.panel.shader.iter())
            .chain(self.panel.weapon.iter())
            .find(|entry| entry.hash == hash)
            .map_or("Item", |entry| entry.name.as_str());
        format!("{name} · Season unknown · Owned: not checked · Save needs a Bungie sign-in")
    }

    /// The name of what a picker's target holds.
    fn equipped(&self, target: Target) -> String {
        let entry = match (target.slot, target.kind) {
            (Some(slot), Kind::Armor) => self.panel.slots[slot].as_ref(),
            (Some(slot), Kind::Ornament) => self.panel.worn(slot),
            (Some(_), Kind::Shader) | (None, Kind::Shader) => self.panel.shader.as_ref(),
            (None, Kind::Weapon) => self.panel.weapon.as_ref(),
            (Some(_), Kind::Weapon) | (None, Kind::Armor) | (None, Kind::Ornament) => None,
        };
        entry.map_or_else(|| "none".to_owned(), |entry| entry.name.clone())
    }

    /// The link `Share` copies: the web's own share encoding, so the link
    /// opens `/look/…` on the site.
    #[must_use]
    pub fn share_link(&self) -> String {
        let payload = self.panel.payload();
        format!(
            "{}/look/{}",
            self.origin.trim_end_matches('/'),
            link::encode(&payload)
        )
    }

    /// The Settings panel: three groups over a scrim, as the site's
    /// flyouts are drawn. The Account chip opens and closes it; escape
    /// closes it; nothing under it takes a click.
    fn settings_panel(&self, layout: &Layout, cx: &mut Context<Self>) -> gpui::AnyElement {
        let info = &self.settings;
        let catalog = &info.catalog;
        let store = &info.store;
        let card_w = if layout.wide {
            tokens::FLY_W
        } else {
            (layout.stage.width() - 2.0 * tokens::INSET_SM).max(tokens::FLY_W / 2.0)
        };
        let inner_w = card_w - 2.0 * (tokens::PANEL_PAD + tokens::HAIRLINE);
        let section_title = |label: &'static str| {
            div()
                .text_size(px(tokens::SECTION_FS))
                .font_weight(tokens::weight(tokens::SECTION_WEIGHT))
                .text_color(tokens::TEXT_3)
                .child(label)
        };
        let line = |label: &'static str, value: String, weak: bool| {
            div()
                .flex()
                .flex_row()
                .gap(px(tokens::INSET_SM))
                .items_baseline()
                .child(
                    div()
                        .w(px(tokens::CARD_LINE_LABEL_W + tokens::INSET_LG))
                        .flex_shrink_0()
                        .text_size(px(tokens::FS_SM))
                        .text_color(tokens::TEXT_3)
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(tokens::FS_SM))
                        .text_color(if weak { tokens::TEXT_2 } else { tokens::TEXT })
                        .text_ellipsis()
                        .child(value),
                )
        };
        let group = |title: &'static str, rows: Vec<gpui::AnyElement>| {
            let mut body = div()
                .flex()
                .flex_col()
                .gap(px(tokens::INSET_SM))
                .child(section_title(title));
            for row in rows {
                body = body.child(row);
            }
            body
        };

        // Catalog: local against remote, the counts, the check.
        let remote = match (&catalog.remote, catalog.checking) {
            (_, true) => "checking…".to_owned(),
            (Some(remote), false) if *remote == catalog.local => {
                format!("{remote} (up to date)")
            }
            (Some(remote), false) => remote.clone(),
            (None, false) => "not checked".to_owned(),
        };
        let network = if catalog.offline {
            "Offline — the local store answers".to_owned()
        } else {
            "Online".to_owned()
        };
        let check = Self::action("Check for updates", false, !catalog.checking).on_click(
            cx.listener(|this, _event, _window, cx| {
                this.start_check();
                cx.notify();
            }),
        );
        let last = catalog.last_check.clone().map_or_else(
            || "Last check: never".to_owned(),
            |at| format!("Last check: {at}"),
        );
        let catalog_group = group(
            "CATALOG",
            vec![
                line("Local", catalog.local.clone(), false).into_any_element(),
                line("Remote", remote, true).into_any_element(),
                line(
                    "Counts",
                    format!("{} armor · {} ornaments", catalog.armor, catalog.ornaments),
                    false,
                )
                .into_any_element(),
                line(
                    "·",
                    format!("{} shaders · {} entries", catalog.shaders, catalog.entries),
                    true,
                )
                .into_any_element(),
                match catalog.remote_counts {
                    Some((armor, ornaments, shaders)) => line(
                        "Remote",
                        format!("{armor} armor · {ornaments} ornaments · {shaders} shaders"),
                        true,
                    )
                    .into_any_element(),
                    None => div().hidden().into_any_element(),
                },
                line("State", network, true).into_any_element(),
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(tokens::INSET_SM))
                    .child(check)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(tokens::FS_XS))
                            .text_color(tokens::TEXT_3)
                            .child(last),
                    )
                    .into_any_element(),
                div()
                    .text_size(px(tokens::FS_SM))
                    .text_color(if catalog.result.starts_with("check failed") {
                        tokens::DANGER
                    } else {
                        tokens::TEXT_2
                    })
                    .child(if catalog.result.is_empty() {
                        "No check yet".to_owned()
                    } else {
                        catalog.result.clone()
                    })
                    .into_any_element(),
                self.settings_check_toggle(cx),
            ],
        );

        // Local data: the path, the categories, download all, clear cache.
        let mut store_rows = vec![
            line("Store", store.path.clone(), true).into_any_element(),
            line(
                "Files",
                format!(
                    "{} files · {}",
                    store.files,
                    crate::settings::bytes(store.bytes)
                ),
                false,
            )
            .into_any_element(),
        ];
        for (category, files, size) in &store.categories {
            store_rows.push(
                line(
                    "·",
                    format!(
                        "{} — {} files · {}",
                        category.label(),
                        files,
                        crate::settings::bytes(*size)
                    ),
                    true,
                )
                .into_any_element(),
            );
        }
        let progress = info.progress();
        let downloading = info.downloading();
        let (bar, progress_line, cancel) = match &progress {
            Some(progress) => {
                let bar = div()
                    .h(px(tokens::METER_H))
                    .w_full()
                    .rounded(px(tokens::RADIUS_MD))
                    .bg(tokens::TRACK)
                    .child(
                        div()
                            .h_full()
                            .w(px(inner_w * progress.fraction()))
                            .rounded(px(tokens::RADIUS_MD))
                            .bg(if progress.phase == crate::settings::Phase::Failed {
                                tokens::DANGER
                            } else {
                                tokens::ACCENT
                            }),
                    )
                    .into_any_element();
                let current = if progress.current.is_empty() {
                    progress.phase.label().to_owned()
                } else {
                    format!("{} — {}", progress.phase.label(), progress.current)
                };
                let cancel = if downloading {
                    Self::action("Cancel", false, true).on_click(cx.listener(
                        |this, _event, _window, cx| {
                            this.settings.cancel_download();
                            cx.notify();
                        },
                    ))
                } else {
                    Self::action("Cancel", false, false)
                };
                (
                    Some(bar),
                    Some(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(tokens::FS_SM))
                                    .text_color(tokens::TEXT)
                                    .child(progress.line()),
                            )
                            .child(
                                div()
                                    .text_size(px(tokens::FS_XS))
                                    .text_color(tokens::TEXT_3)
                                    .text_ellipsis()
                                    .child(current),
                            )
                            .into_any_element(),
                    ),
                    Some(cancel.into_any_element()),
                )
            }
            None => (None, None, None),
        };
        let download = Self::action(
            "Download all",
            true,
            !downloading && self.snapshot.is_some(),
        )
        .on_click(cx.listener(|this, _event, _window, cx| {
            this.start_download_all();
            cx.notify();
        }));
        let clear = Self::action("Clear cache", false, store.files > 0 && !downloading).on_click(
            cx.listener(|this, _event, _window, cx| {
                this.settings.confirm_clear = true;
                cx.notify();
            }),
        );
        let clear_row = if info.confirm_clear {
            div()
                .flex()
                .flex_col()
                .gap(px(tokens::INSET_SM))
                .p(px(tokens::INSET_MD))
                .rounded(px(tokens::RADIUS_MD))
                .border_1()
                .border_color(tokens::DANGER)
                .child(
                    div()
                        .text_size(px(tokens::FS_SM))
                        .text_color(tokens::TEXT)
                        .child(format!(
                            "Delete {} files ({})? catalog.json stays, so the picker still works offline.",
                            store.files,
                            crate::settings::bytes(store.bytes)
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(tokens::INSET_SM))
                        .child(
                            Self::action("Delete files", true, true).on_click(cx.listener(
                                |this, _event, _window, cx| {
                                    this.clear_cache();
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            Self::action("Keep files", false, true).on_click(cx.listener(
                                |this, _event, _window, cx| {
                                    this.settings.confirm_clear = false;
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(tokens::INSET_SM))
                .child(download)
                .child(clear)
                .child(
                    Self::action("Reset to defaults", false, true).on_click(cx.listener(
                        |this, _event, _window, cx| {
                            this.settings.reset_defaults();
                            cx.notify();
                        },
                    )),
                )
                .child(if let Some(cancel) = cancel {
                    cancel
                } else {
                    div().hidden().into_any_element()
                })
                .into_any_element()
        };
        let mut local_rows = store_rows;
        if let Some(bar) = bar {
            local_rows.push(bar);
        }
        if let Some(line) = progress_line {
            local_rows.push(line);
        }
        local_rows.push(
            div()
                .flex()
                .flex_col()
                .gap(px(tokens::INSET_SM))
                .child(clear_row)
                .child(
                    div()
                        .text_size(px(tokens::FS_XS))
                        .text_color(tokens::TEXT_3)
                        .child(if info.notice.is_empty() {
                            "Downloads are content-addressed: an item the store has is skipped."
                                .to_owned()
                        } else {
                            info.notice.clone()
                        }),
                )
                .into_any_element(),
        );
        let local_group = group("LOCAL DATA", local_rows);

        // About: the build, the GPU and the site.
        let about_group = group(
            "ABOUT",
            vec![
                line("Version", env!("CARGO_PKG_VERSION").to_owned(), false).into_any_element(),
                line("Target", crate::settings::target(), true).into_any_element(),
                line("GPU", crate::gpu::adapter(), true).into_any_element(),
                div()
                    .id("site")
                    .cursor_pointer()
                    .text_size(px(tokens::FS_SM))
                    .text_color(tokens::ACCENT)
                    .child("d2fl.prism.am")
                    .on_click(cx.listener(|this, _event, _window, cx| {
                        cx.open_url(&this.origin);
                    }))
                    .into_any_element(),
            ],
        );

        let body = div()
            .id("settings-body")
            .flex()
            .flex_col()
            .gap(px(tokens::PANEL_GAP))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(catalog_group)
            .child(local_group)
            .child(about_group);
        let close = div()
            .id("settings-close")
            .flex()
            .items_center()
            .justify_center()
            .w(px(tokens::H_MD))
            .h(px(tokens::H_MD))
            .rounded_full()
            .border_1()
            .border_color(tokens::LINE)
            .text_color(tokens::TEXT_2)
            .cursor_pointer()
            .hover(|style| style.bg(tokens::WASH_HOVER).text_color(tokens::TEXT))
            .child("×")
            .on_click(cx.listener(|this, _event, _window, cx| {
                this.close_settings();
                cx.notify();
            }));
        let title = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(px(tokens::FLY_TITLE_FS))
                    .font_weight(tokens::weight(tokens::FLY_TITLE_WEIGHT))
                    .font_family(tokens::FONT_DISPLAY)
                    .child("Settings"),
            )
            .child(
                div()
                    .text_size(px(tokens::FS_XS))
                    .text_color(tokens::TEXT_3)
                    .child("Destiny Fashion Lab — what this app keeps and plays"),
            );
        let card = div()
            .id("settings")
            .flex()
            .flex_col()
            .gap(px(tokens::FLY_GAP))
            .w(px(card_w))
            .max_h(px(
                (layout.columns_y.1 - layout.columns_y.0).max(tokens::FLY_W)
            ))
            .p(px(tokens::PANEL_PAD))
            .rounded(px(tokens::FLY_RADIUS))
            .border_1()
            .border_color(tokens::BORDER_STRONG)
            .bg(tokens::FLY_BG)
            .shadow(vec![
                gpui::BoxShadow::new(
                    px(0.0),
                    px(tokens::SHADOW_3_Y),
                    tokens::SHADOW_3_COLOR.into(),
                )
                .blur_radius(px(tokens::SHADOW_3_BLUR)),
            ])
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(tokens::INSET_MD))
                    .child(title)
                    .child(close),
            )
            .child(body);
        div()
            .id("settings-scrim")
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .flex()
            .items_center()
            .justify_center()
            .p(px(tokens::INSET_MD))
            .bg(tokens::SCRIM)
            .child(card)
            .into_any_element()
    }

    /// The "Check for updates on launch" switch of the Catalog group.
    fn settings_check_toggle(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let on = self.settings.prefs.auto_check;
        div()
            .id("auto-check")
            .flex()
            .flex_row()
            .items_center()
            .gap(px(tokens::INSET_SM))
            .cursor_pointer()
            .child(
                div()
                    .w(px(tokens::H_SM))
                    .h(px(tokens::H_SM / 2.0))
                    .rounded_full()
                    .bg(if on { tokens::ACCENT } else { tokens::TRACK })
                    .child(
                        div()
                            .mt(px(tokens::HAIRLINE))
                            .ml(px(if on {
                                tokens::H_SM / 2.0
                            } else {
                                tokens::HAIRLINE
                            }))
                            .w(px(tokens::H_SM / 2.0 - 2.0 * tokens::HAIRLINE))
                            .h(px(tokens::H_SM / 2.0 - 2.0 * tokens::HAIRLINE))
                            .rounded_full()
                            .bg(tokens::TEXT),
                    ),
            )
            .child(
                div()
                    .text_size(px(tokens::FS_SM))
                    .text_color(tokens::TEXT_2)
                    .child("Check for updates on launch"),
            )
            .on_click(cx.listener(|this, _event, _window, cx| {
                let on = !this.settings.prefs.auto_check;
                this.settings.set_auto_check(on);
                cx.notify();
            }))
            .into_any_element()
    }

    /// Whether a worker still owes the panel something, so the watcher
    /// keeps the frames coming at its 100 ms pace (≤ 10 Hz).
    #[must_use]
    pub fn workers_busy(&self) -> bool {
        self.settings.downloading()
            || self.settings.catalog.checking
            || self.clip_loading.is_some()
            || self.detail_loading.is_some()
    }

    /// Picks up workers as they land, at most ten times a second, without
    /// blocking a drag.
    fn watch_workers(cx: &mut Context<Self>) {
        let already = cx
            .try_global::<WorkersWatching>()
            .is_some_and(|flag| flag.0.get());
        if already {
            return;
        }
        let started = cx.default_global::<WorkersWatching>();
        started.0.set(true);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(crate::settings::REPAINT)
                    .await;
                let more = this
                    .update(cx, |this, cx| {
                        this.poll_workers();
                        let busy = this.workers_busy();
                        if busy {
                            cx.notify();
                        } else {
                            cx.default_global::<WorkersWatching>().0.set(false);
                        }
                        busy
                    })
                    .unwrap_or(false);
                if !more {
                    break;
                }
            }
        })
        .detach();
    }

    /// The animation clock: a frame every 33 ms while the clip plays.
    fn run_clock(cx: &mut Context<Self>) {
        if cx
            .try_global::<ClockRunning>()
            .is_some_and(|flag| flag.0.get())
        {
            return;
        }
        cx.default_global::<ClockRunning>().0.set(true);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                let more = this
                    .update(cx, |this, cx| {
                        let running = this.panel.playing && this.clip.is_some();
                        if running {
                            this.advance(0.033);
                            cx.notify();
                        } else {
                            cx.default_global::<ClockRunning>().0.set(false);
                        }
                        running
                    })
                    .unwrap_or(false);
                if !more {
                    break;
                }
            }
        })
        .detach();
    }

    /// The phone layout: the stage on top, the tabs, then one column (or the
    /// picker, below the stage, while one is open).
    fn phone(
        &self,
        layout: &Layout,
        frame: Option<Arc<RenderImage>>,
        focus: &FocusHandle,
        search: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let (stage_top, stage_bottom) = layout.phone_stage_y;
        let folded = self.panel.phone_folded;
        let (_, panel_bottom) = layout.phone_panel_y;
        // Folded, the stage takes the panel's room but leaves the tab row
        // (and its gap) under it, as the web's folded grid does.
        let stage_h = if folded {
            panel_bottom - stage_top - tokens::H_MD - tokens::INSET_SM
        } else {
            stage_bottom - stage_top
        };
        let stage = self.stage(frame, layout.stage.width(), stage_h, focus, None, cx);
        let below = if let Some(target) = self.panel.open_target() {
            div()
                .flex_1()
                .min_h_0()
                .relative()
                .child(self.picker(target, layout.stage.width(), search, cx))
                .into_any_element()
        } else {
            let options: Vec<(&'static str, bool)> = PhoneTab::ALL
                .iter()
                .map(|tab| (tab.label(), *tab == self.panel.phone_tab))
                .collect();
            let tabs = self.segmented(&options, cx, |this, index, _cx| {
                this.panel.phone_tab = PhoneTab::ALL[index.min(PhoneTab::ALL.len() - 1)];
            });
            let fold = div()
                .id("phone-fold")
                .flex()
                .items_center()
                .justify_center()
                .w(px(tokens::H_MD))
                .h(px(tokens::H_MD))
                .rounded_full()
                .border_1()
                .border_color(tokens::LINE)
                .text_size(px(tokens::FS_MD))
                .text_color(tokens::TEXT_2)
                .cursor_pointer()
                .hover(|style| style.bg(tokens::WASH_HOVER).text_color(tokens::TEXT))
                .child(if folded { "^" } else { "v" })
                .on_click(cx.listener(|this, _event, _window, cx| {
                    this.panel.phone_folded = !this.panel.phone_folded;
                    cx.notify();
                }));
            let row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(tokens::INSET_SM))
                .child(div().flex_1().min_w_0().child(tabs))
                .child(fold);
            if folded {
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(px(tokens::INSET_SM))
                    .child(row)
                    .into_any_element()
            } else {
                let panel = match self.panel.phone_tab {
                    PhoneTab::Armor => self.armor_column(layout, cx),
                    PhoneTab::Look | PhoneTab::Pose => self.outfit_column(layout, cx),
                };
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(px(tokens::INSET_SM))
                    .child(row)
                    .child(
                        div()
                            .id("phone-panel")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .child(panel),
                    )
                    .into_any_element()
            }
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(tokens::INSET_SM))
            .p(px(tokens::INSET_SM))
            .child(stage)
            .child(below)
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(status) = self.poll_reload() {
            self.status = status;
        }
        self.poll_workers();
        if self.workers_busy() {
            Self::watch_workers(cx);
        }
        if self.panel.playing && self.clip.is_some() {
            Self::run_clock(cx);
        }
        let _owed = self.take_stage_redraw();
        self.start_icon_downloads(cx);
        let bounds = window.bounds().size;
        let width: f32 = bounds.width.into();
        let height: f32 = bounds.height.into();
        self.window_size = (width, height);
        let layout = self.rects(width, height);
        self.phone_now = !layout.wide;
        let scale = window.scale_factor();
        let focus = self.focus.get_or_insert_with(|| cx.focus_handle()).clone();
        let search = self
            .search_focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        let header = self.header(&layout, cx);
        let body = if layout.wide {
            let (top, bottom) = layout.columns_y;
            let column_h = (bottom - top).max(1.0);
            let stage_w = (layout.stage.right - layout.stage.left).max(1.0);
            let frame = self.frame_for([
                (stage_w * scale).max(1.0) as u32,
                (column_h * scale).max(1.0) as u32,
            ]);
            let picker = self
                .panel
                .open_target()
                .map(|target| self.picker(target, stage_w, &search, cx));
            self.set_stage_geometry((layout.stage.left, layout.columns_y.0), (stage_w, column_h));
            let stage = self.stage(frame, stage_w, column_h, &focus, picker, cx);
            div()
                .flex()
                .flex_row()
                .flex_1()
                .min_h_0()
                .gap(px(tokens::EDITOR_GAP))
                .px(px(tokens::EDITOR_PAD_X))
                .pt(px(tokens::EDITOR_PAD_TOP))
                .pb(px(tokens::EDITOR_PAD_BOTTOM))
                .child(self.armor_column(&layout, cx))
                .child(stage)
                .child(self.outfit_column(&layout, cx))
        } else {
            let (stage_top, _) = layout.phone_stage_y;
            let stage_w = (layout.stage.right - layout.stage.left).max(1.0);
            let _ = stage_top;
            let (_, stage_bottom) = layout.phone_stage_y;
            let (stage_top, _) = layout.phone_stage_y;
            let frame = self.frame_for([
                (stage_w * scale).max(1.0) as u32,
                ((stage_bottom - stage_top) * scale).max(1.0) as u32,
            ]);
            self.set_stage_geometry(
                (tokens::INSET_SM, stage_top),
                (stage_w, (stage_bottom - stage_top).max(1.0)),
            );
            self.phone(&layout, frame, &focus, &search, cx)
        };
        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(tokens::BG)
            .text_color(tokens::TEXT)
            .font_family(tokens::FONT_BODY)
            .text_size(px(tokens::FS_MD))
            .child(header)
            .child(body);
        if !self.settings.open && self.hover.is_some() {
            root = root.child(self.hover_card());
        }
        if self.settings.open {
            let panel = self.settings_panel(&layout, cx);
            root = root.child(panel);
        }
        root
    }
}

/// Whether the worker watcher is running: globals are shared by the GPUI
/// app, so two renders cannot start two watchers.
struct WorkersWatching(std::cell::Cell<bool>);
impl gpui::Global for WorkersWatching {}
impl Default for WorkersWatching {
    fn default() -> Self {
        Self(std::cell::Cell::new(false))
    }
}

/// Whether the animation clock is running.
struct ClockRunning(std::cell::Cell<bool>);
impl gpui::Global for ClockRunning {}
impl Default for ClockRunning {
    fn default() -> Self {
        Self(std::cell::Cell::new(false))
    }
}

/// A destination of the Share menu, as the web's `editor::share`.
struct ShareSite {
    label: &'static str,
    href: String,
}

/// Where to post `url` with `text`: X, Reddit and Bluesky, percent-encoded
/// into the query string, exactly as the site builds them.
fn share_links(url: &str, text: &str) -> [ShareSite; 3] {
    let url_param = encode_component(url);
    let text_param = encode_component(text);
    let bluesky = encode_component(&format!("{text} {url}"));
    [
        ShareSite {
            label: "X",
            href: format!("https://twitter.com/intent/tweet?url={url_param}&text={text_param}"),
        },
        ShareSite {
            label: "Reddit",
            href: format!("https://www.reddit.com/submit?url={url_param}&title={text_param}"),
        },
        ShareSite {
            label: "Bluesky",
            href: format!("https://bsky.app/intent/compose?text={bluesky}"),
        },
    ]
}

/// `text` with everything but the unreserved characters percent-encoded, as
/// `state::api::encode_component` does for the web.
fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The fields of `/api/items/{hash}` the details line reads.
#[derive(serde::Deserialize)]
struct DetailDocument {
    name: String,
    kind: String,
    #[serde(default)]
    slot: Option<String>,
    #[serde(default)]
    season: Option<i64>,
    #[serde(default)]
    source: Option<String>,
}

/// The share encoding, shared with the web: the same file, so a link made
/// here is a link `/look/…` there.
#[path = "../../state/src/link.rs"]
#[allow(
    dead_code,
    reason = "the share codec: the shell encodes a link, the site decodes it"
)]
mod link;

/// What the shell starts with: the capture flags and the account chip's
/// panel, all off on a plain run.
#[derive(Clone, Copy, Debug, Default)]
pub struct StartState {
    pub settings: bool,
    pub download: bool,
    /// The picker to open on the first frame (the capture harness).
    pub picker: Option<Target>,
    pub filters: bool,
    pub pose_tab: bool,
    /// Open the hover card on the picker's first tile (captures).
    pub hover: bool,
    /// Turn a joint and show its accent (captures).
    pub joint: bool,
}

/// Runs the shell: a window, hidden and inactive unless `visible`.
///
/// # Errors
/// The platform could not start or the window could not be built.
#[allow(clippy::too_many_arguments, reason = "the shell's start state")]
pub fn run(
    scene: item::Scene,
    panel: Panel,
    net: Arc<Net>,
    snapshot: Option<Arc<crate::catalog::Snapshot>>,
    visible: bool,
    size: (u32, u32),
    start: StartState,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut shell = Shell::new(net, panel)
        .with_snapshot(snapshot)
        .with_scene(scene);
    if start.pose_tab {
        shell.panel.tab = Tab::Pose;
    }
    if start.settings {
        let _ = shell.open_settings();
    }
    if start.download {
        shell.start_download_all();
    }
    if let Some(target) = start.picker {
        shell.show_picker(target);
        shell.panel.filters_open = start.filters;
    }
    if start.hover {
        shell.set_window_size((size.0 as f32, size.1 as f32));
        shell.demo_hover((size.0 as f32 * 0.32, size.1 as f32 * 0.52));
    }
    if start.joint {
        shell.panel.tab = Tab::Pose;
        shell.demo_joint();
    }
    application().run(move |cx: &mut App| {
        let bounds = gpui::Bounds::new(
            gpui::point(px(40.0), px(40.0)),
            gpui::size(px(size.0 as f32), px(size.1 as f32)),
        );
        // Shown without asking for the focus: the Windows platform shows a
        // window through its placement, and a placement taken from a hidden
        // window would keep it hidden when it is also asked for the focus.
        let options = WindowOptions {
            show: visible,
            focus: false,
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| {
            window.set_window_title("Destiny Fashion Lab — Editor");
            cx.new(|cx| {
                let mut shell = shell;
                shell.focus = Some(cx.focus_handle());
                shell
            })
        });
        opened.detach();
        if !visible {
            cx.activate(false);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Shell;
    use crate::panel::Panel;
    use crate::store::{Net, Store};
    use std::sync::Arc;

    fn net() -> Arc<Net> {
        let dir = std::env::temp_dir().join(format!("dfl-ui-test-{}", std::process::id()));
        let store = Store::open(&dir, false).expect("the store opens");
        Net::new(store)
    }

    fn shell() -> Shell {
        Shell::new(
            net(),
            Panel::new("titan", Vec::new(), None, std::array::from_fn(|_| None)),
        )
    }

    fn scene_shell() -> Shell {
        let mut shell = shell();
        shell.camera = Some(crate::math::Camera::framing([-0.5; 3], [0.5; 3]));
        shell
    }

    fn lists() -> [Vec<crate::panel::Entry>; 5] {
        std::array::from_fn(|slot| {
            vec![
                crate::panel::Entry {
                    hash: 100 + slot as u32,
                    name: "a".into(),
                    icon: None,
                    ..crate::panel::Entry::default()
                },
                crate::panel::Entry {
                    hash: 200 + slot as u32,
                    name: "b".into(),
                    icon: None,
                    ..crate::panel::Entry::default()
                },
            ]
        })
    }

    #[test]
    fn the_share_sites_are_the_webs_percent_encoded_urls() {
        let [x, reddit, bluesky] =
            super::share_links("https://dfl.test/look/aB3?x=1&y=2", "Frost & Fire");
        assert_eq!(x.label, "X");
        assert_eq!(
            x.href,
            "https://twitter.com/intent/tweet?url=https%3A%2F%2Fdfl.test%2Flook%2FaB3%3Fx%3D1%26y%3D2\
             &text=Frost%20%26%20Fire"
        );
        assert_eq!(reddit.label, "Reddit");
        assert!(
            reddit
                .href
                .starts_with("https://www.reddit.com/submit?url=")
        );
        assert_eq!(bluesky.label, "Bluesky");
        assert!(
            bluesky
                .href
                .ends_with("https%3A%2F%2Fdfl.test%2Flook%2FaB3%3Fx%3D1%26y%3D2")
        );
        assert_eq!(super::encode_component("a b/é"), "a%20b%2F%C3%A9");
    }

    #[test]
    fn the_share_link_is_the_sites_look_page() {
        let mut shell = shell();
        shell.panel = Panel::new(
            "titan",
            Vec::new(),
            Some(crate::panel::Entry {
                hash: 3,
                name: "3 Connections".into(),
                ..crate::panel::Entry::default()
            }),
            [
                Some(crate::panel::Entry {
                    hash: 42,
                    name: "Helm".into(),
                    ..crate::panel::Entry::default()
                }),
                None,
                None,
                None,
                None,
            ],
        );
        let link = shell.share_link();
        let prefix = format!("{}/look/", crate::item::ORIGIN);
        assert!(link.starts_with(&prefix), "{link}");
        assert!(
            link.len() > prefix.len(),
            "the link holds the outfit: {link}"
        );
    }

    #[test]
    fn a_drag_turns_the_camera_and_owes_a_frame() {
        let mut shell = scene_shell();
        let yaw = shell.camera.expect("a camera").yaw;
        shell.take_stage_redraw();
        shell.drag(10.0, 0.0);
        assert!(
            (shell.camera.expect("a camera").yaw - yaw).abs() > 1e-4,
            "yaw moved"
        );
        assert!(shell.take_stage_redraw(), "the stage owes a frame");
        assert!(!shell.take_stage_redraw(), "idle again");
    }

    #[test]
    fn a_wheel_changes_the_distance_and_owes_a_frame() {
        let mut shell = scene_shell();
        let distance = shell.camera.expect("a camera").distance;
        shell.wheel(0.5);
        assert!((shell.camera.expect("a camera").distance - distance).abs() > 1e-4);
        assert!(shell.take_stage_redraw());
    }

    #[test]
    fn space_toggles_the_rotation_and_r_resets_the_camera() {
        let mut shell = scene_shell();
        let was = shell.auto_rotate;
        assert!(shell.key(" "));
        assert_ne!(shell.auto_rotate, was);
        let yaw = shell.camera.expect("a camera").yaw;
        shell.drag(5.0, 0.0);
        assert_ne!(shell.camera.expect("a camera").yaw, yaw);
        assert!(shell.key("r"));
        assert_eq!(shell.camera.expect("a camera").yaw, yaw, "r resets");
        assert!(!shell.key("x"), "an unknown key is not consumed");
    }

    #[test]
    fn typing_narrows_the_filter_and_leaves_the_camera() {
        let mut shell = scene_shell();
        shell.panel = Panel::new(
            "titan",
            vec![
                crate::panel::Entry {
                    hash: 1,
                    name: "Photo Finish".into(),
                    icon: None,
                    ..crate::panel::Entry::default()
                },
                crate::panel::Entry {
                    hash: 2,
                    name: "Skele-Ghaul".into(),
                    icon: None,
                    ..crate::panel::Entry::default()
                },
            ],
            None,
            std::array::from_fn(|_| None),
        );
        let yaw = shell.camera.expect("a camera").yaw;
        for c in "photo".chars() {
            shell.type_char(c);
        }
        assert_eq!(shell.panel.filtered_shaders().len(), 1);
        assert_eq!(shell.camera.expect("a camera").yaw, yaw, "the camera stays");
        shell.backspace();
        assert_eq!(shell.panel.filter, "phot");
    }

    #[test]
    fn the_search_field_swallows_keys_and_leaves_the_camera() {
        let mut shell = scene_shell();
        shell.panel = Panel::new(
            "titan",
            vec![
                crate::panel::Entry {
                    hash: 1,
                    name: "Photo Finish".into(),
                    icon: None,
                    ..crate::panel::Entry::default()
                },
                crate::panel::Entry {
                    hash: 2,
                    name: "Skele-Ghaul".into(),
                    icon: None,
                    ..crate::panel::Entry::default()
                },
            ],
            None,
            std::array::from_fn(|_| None),
        );
        shell.search_focused = true;
        let yaw = shell.camera.expect("a camera").yaw;
        assert!(shell.search_key("p"));
        assert_eq!(shell.panel.filter, "p");
        assert!(shell.search_key("r"), "the field consumes it");
        assert!(shell.search_key(" "), "and space too");
        assert_eq!(
            shell.camera.expect("a camera").yaw,
            yaw,
            "the camera did not move"
        );
        assert_eq!(shell.panel.filter, "pr ", "r and space went into the text");
        for _ in 0..3 {
            assert!(shell.search_key("backspace"));
        }
        assert_eq!(shell.panel.filter, "");
        assert!(shell.search_key("escape"));
        assert!(!shell.search_focused, "escape drops the focus");
    }

    #[test]
    fn escape_closes_the_picker_and_the_new_menu() {
        let mut shell = shell();
        shell.new_open = true;
        shell.panel.open(crate::panel::Target {
            slot: Some(0),
            kind: dfl_types::outfit::Kind::Ornament,
        });
        assert!(shell.key("escape"));
        assert!(!shell.new_open);
        assert_eq!(shell.panel.open_target(), None);
    }

    #[test]
    fn a_slot_click_opens_that_slot_only() {
        let mut shell = shell();
        assert_eq!(shell.click_slot(2), Some(2));
        assert_eq!(
            shell.panel.open_target().map(|target| target.slot),
            Some(Some(2))
        );
        assert!(
            shell.panel.entries.is_empty(),
            "the caller fetches the list"
        );
        assert_eq!(shell.click_slot(9), None);
    }

    #[test]
    fn an_entry_click_equips_and_asks_for_one_reload() {
        let mut shell = shell();
        shell.click_slot(0);
        shell.set_entries(0, lists()[0].clone());
        assert!(shell.click_entry(1));
        assert_eq!(
            shell.panel.slots[0].as_ref().map(|entry| entry.hash),
            Some(200)
        );
        assert_eq!(shell.reloads(), 1);
        assert!(shell.panel.open_target().is_none(), "the picker closes");
        assert!(shell.take_reload().is_some());
        assert!(shell.take_reload().is_none(), "taken once");
    }

    #[test]
    fn a_tile_click_toggles_its_picker_and_asks_for_its_query() {
        let mut shell = shell();
        let target = crate::panel::Target {
            slot: Some(1),
            kind: dfl_types::outfit::Kind::Ornament,
        };
        let query = shell.click_tile(target).expect("the picker opens");
        assert_eq!(query, "kind=ornament&class=titan&slot=arms&page_size=100");
        assert_eq!(shell.panel.open_target(), Some(target));
        assert_eq!(shell.click_tile(target), None, "the same tile closes it");
    }

    #[test]
    fn a_random_click_changes_all_five_and_asks_for_one_reload() {
        let mut shell = shell();
        assert!(shell.click_random(lists(), 9));
        assert_eq!(shell.reloads(), 1);
        assert!(shell.panel.slots.iter().all(Option::is_some));
        assert!(shell.take_stage_redraw(), "the click asked for a frame");
        assert!(!shell.take_stage_redraw(), "and only one");
    }

    #[test]
    fn the_stage_renders_once_per_change_and_never_while_idle() {
        let mut shell = shell();
        assert!(shell.take_stage_redraw(), "a fresh shell owes one frame");
        assert!(!shell.take_stage_redraw(), "idle: nothing is owed");
        assert_eq!(shell.redraws(), 1, "one render per change");
        assert!(!shell.take_stage_redraw());
        assert_eq!(shell.redraws(), 1, "three idle passes, no render");
    }

    #[test]
    fn the_shell_lays_out_with_the_panels_rules() {
        let shell = shell();
        for (width, height) in [(1600.0f32, 1000.0f32), (1000.0, 800.0), (390.0, 844.0)] {
            let layout = shell.rects(width, height);
            assert_eq!(
                layout,
                crate::panel::layout(width, height, shell.panel.collapsed)
            );
            if layout.wide {
                let total = layout.left.width()
                    + layout.stage.width()
                    + layout.right.width()
                    + 2.0 * crate::tokens::EDITOR_GAP
                    + 2.0 * crate::tokens::EDITOR_PAD_X;
                assert!((total - width).abs() < 1e-3);
            } else {
                assert_eq!(layout.stage.width(), width - 2.0 * crate::tokens::INSET_SM);
                assert!(layout.phone_stage_y.1 > layout.phone_stage_y.0);
                assert!(layout.phone_panel_y.1 > layout.phone_panel_y.0);
            }
        }
    }

    #[test]
    fn a_scene_lands_its_worn_items_in_the_slots() {
        let scene = crate::item::Scene {
            name: "titan set".to_owned(),
            worn: std::array::from_fn(|slot| {
                (slot == 0).then(|| crate::item::Worn {
                    hash: 42,
                    name: "AION Flowing Cowl".to_owned(),
                    icon: None,
                })
            }),
            shader: None,
            weapon_entry: None,
            batches: Vec::new(),
            min: [-0.5; 3],
            max: [0.5; 3],
            animations: None,
            iridescence: None,
            skeleton: None,
            clip: None,
            pose: None,
            table: None,
            weapon: Vec::new(),
            weapon_name: None,
        };
        let shell = shell().with_scene(scene);
        assert_eq!(
            shell.panel.slots[0].as_ref().map(|entry| entry.hash),
            Some(42)
        );
        assert!(shell.panel.slots[1].is_none());
    }
}
