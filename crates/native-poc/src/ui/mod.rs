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
mod build;
mod columns;
mod details;
mod header;
mod icons;
mod input;
mod phone;
mod picker;
mod pose;
mod render;
mod run;
mod scene;
mod settings_view;
mod stage;
#[cfg(test)]
mod tests;
mod workers;

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use gpui::{FocusHandle, Point, RenderImage};

use crate::gpu::StageView;
use crate::item;
use crate::math::Camera;
use crate::panel::{self, Entry, Panel};
use crate::store::Net;
use dfl_types::pose::{JointId, PoseAngles};

pub use run::{StartState, run};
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
    /// The offscreen stage: built with the first frame, then resized and handed each new scene.
    stage_view: Option<StageView>,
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
