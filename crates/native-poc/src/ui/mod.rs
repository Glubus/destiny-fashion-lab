//! The GPUI shell over `panel::Panel`, laid out as the web editor is: the
//! site header, then the three columns of `EditorLayout` (the armor column,
//! the stage with its floating bar and status line, the outfit column), or
//! on a phone the stage on top, the tab row and one column under it. The
//! components (buttons, tiles, cards, tabs) are GlubusUI's (`glubus_ui::gpui`);
//! every colour, radius, length and type size comes from its `tokens`, read
//! out of the web app's own sheets.
//!
//! `--ui` is the only path that opens a window, and it opens hidden and
//! inactive unless `--windowed` says otherwise.

mod columns;
mod details;
mod header;
mod input;
mod phone;
mod picker;
mod pose;
mod scene;
mod settings_view;
mod stage;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use gpui::{
    App, Context, FocusHandle, IntoElement, Point, Render, RenderImage, Window, WindowBounds,
    WindowOptions, div, prelude::*,
};
use gpui_platform::application;

use crate::gpu::StageView;
use crate::item;
use crate::math::Camera;
use crate::panel::{self, Entry, Layout, Panel, Tab, Target};
use crate::store::{self, Net};
use dfl_types::pose::{JointId, PoseAngles};
use glubus_ui::gpui::tokens::{self, px};

pub use scene::SceneCache;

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
    /// The load in flight.
    loading: Option<scene::SceneLoad>,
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
    pub(super) fn icons(&self) -> Vec<String> {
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
    pub(super) fn start_icon_downloads(&mut self, cx: &mut Context<Self>) {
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

    /// The store's path for an icon, once it is on disk.
    pub(super) fn icon_path(&self, icon: &str) -> Option<PathBuf> {
        let url = store::icon_url(&self.origin, icon)?;
        let path = self.net.store.path(&url);
        path.exists().then_some(path)
    }

    /// The icon file of `entry` once it is on disk, for its tile.
    pub(super) fn entry_icon(&self, entry: Option<&Entry>) -> Option<PathBuf> {
        self.icon_path(entry?.icon.as_deref()?)
    }

    /// The rects the shell lays out with.
    #[must_use]
    pub fn rects(&self, width: f32, height: f32) -> Layout {
        panel::layout(width, height, self.panel.collapsed)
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
    pub(super) fn watch_workers(cx: &mut Context<Self>) {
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
            let (stage_top, stage_bottom) = layout.phone_stage_y;
            let stage_w = (layout.stage.right - layout.stage.left).max(1.0);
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
