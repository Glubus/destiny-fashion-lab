//! The command line: every flag the binary reads.

use crate::item;

pub struct Args {
    pub class: String,
    pub shader: u32,
    pub origin: String,
    pub snapshot: Option<(String, u32, u32)>,
    /// Seconds of dye animation to render at; the window keeps its own clock.
    pub time: f32,
    /// Slot name → catalog hash, replacing what the catalog would pick.
    pub items: Vec<(String, u32)>,
    pub iridescence: bool,
    /// Start the window visible and focused; it starts minimized otherwise.
    pub windowed: bool,
    /// Draw the studio (probe, floor, backdrop) around the guardian.
    pub studio: bool,
    /// Clip to play on the skeleton; the bind pose when absent.
    pub clip: Option<String>,
    /// Write one frame per batch and the audit table here.
    pub debug_batches: Option<String>,
    /// Write the flat batch id maps (bind and `time`) here.
    pub debug_ids: Option<String>,
    /// A weapon in the right hand: a catalog hash, or the default rifle.
    pub weapon: Option<u32>,
    /// Open a hidden GPUI window and quit: the crate's feasibility probe.
    pub gpui_probe: bool,
    /// Measure the GPUI bridge's readback: width, height, frames.
    pub bridge_bench: Option<(u32, u32, u32)>,
    /// Drive the panel's actions through the real catalog and renderer, no
    /// window, and write the assertions.
    pub ui_selftest: bool,
    /// The GPUI shell: the only path that opens a window.
    pub ui: bool,
    /// One glTF mesh per batch, bind pose or posed at `--time`.
    pub export_glb: Option<String>,
    /// Print the game effect inventory of the loaded items and stop.
    pub effects: bool,
    /// Draw the parts whose table entry has a program with it.
    pub game_shaders: bool,
    /// Print the diagnostic lines.
    pub verbose: bool,
    /// The armour's own key-light shadow.
    pub self_shadow: bool,
    /// Screen-space ambient occlusion.
    pub ssao: bool,
    /// The local asset store, read before the network; `--offline` makes a
    /// miss an error.
    pub offline: bool,
    /// The store's data directory (`%LOCALAPPDATA%/dfl/native` by default).
    pub data_dir: Option<String>,
    /// The shell window's size, in logical pixels.
    pub ui_size: (u32, u32),
    /// Print what the local store holds and stop.
    pub store_stats: bool,
    /// Refresh the catalog snapshot and print the version gate's line, then stop.
    pub refresh_catalog: bool,
    /// Open the shell's phone layout folded (the `--ui-fold` harness flag).
    pub ui_fold: bool,
    /// Open the shell with its Settings panel showing (a capture flag).
    pub ui_settings: bool,
    /// Open Settings and start "Download all" (a capture flag).
    pub ui_download: bool,
    /// Open the helmet's shader picker, its filter menu, or the Pose tab
    /// (capture flags).
    pub ui_picker: bool,
    pub ui_filters: bool,
    pub ui_pose: bool,
    /// Open the picker with the hover card on its first tile (capture).
    pub ui_hover: bool,
    /// Turn a joint on the stage and show the handles (capture).
    pub ui_joint: bool,
    /// Measure the stage's frame times: drag p50/p95, the release's refine
    /// and click-to-image, at 1600×1000 and 900×1000.
    pub ui_perf: bool,
}

pub fn glsl_probe_paths() -> Option<(String, String)> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--glsl-probe" {
            return Some((args.next()?, args.next()?));
        }
    }
    None
}

pub fn parse_args() -> Args {
    let mut class = item::DEFAULT_CLASS.to_owned();
    let mut shader = item::DEFAULT_SHADER;
    let mut origin = item::ORIGIN.to_owned();
    let mut snapshot = None;
    let mut width = 900u32;
    let mut height = 1100u32;
    let mut time = 0.0f32;
    let mut items = Vec::new();
    let mut iridescence = true;
    let mut windowed = false;
    let mut studio = true;
    let mut clip = None;
    let mut debug_batches = None;
    let mut debug_ids = None;
    let mut weapon = None;
    let mut gpui_probe = false;
    let mut bridge_bench = None;
    let mut ui_selftest = false;
    let mut ui = false;
    let mut export_glb = None;
    let mut effects = false;
    let mut game_shaders = true;
    let mut verbose = false;
    let mut self_shadow = true;
    let mut ssao = true;
    let mut offline = false;
    let mut data_dir = None;
    let mut ui_size = (1600u32, 1000u32);
    let mut store_stats = false;
    let mut refresh_catalog = false;
    let mut ui_fold = false;
    let mut ui_settings = false;
    let mut ui_download = false;
    let mut ui_picker = false;
    let mut ui_filters = false;
    let mut ui_pose = false;
    let mut ui_hover = false;
    let mut ui_joint = false;
    let mut ui_perf = false;
    let mut args = std::env::args().skip(1);
    let mut pending: Option<String> = None;
    while let Some(arg) = pending.take().or_else(|| args.next()) {
        match arg.as_str() {
            "--class" => {
                if let Some(value) = args.next() {
                    class = value;
                }
            }
            "--shader" => {
                if let Some(value) = args.next().and_then(|v| v.parse().ok()) {
                    shader = value;
                }
            }
            "--origin" => {
                if let Some(value) = args.next() {
                    origin = value;
                }
            }
            "--snapshot" => {
                if let Some(value) = args.next() {
                    snapshot = Some(value);
                }
            }
            "--width" => {
                if let Some(value) = args.next().and_then(|v| v.parse().ok()) {
                    width = value;
                }
            }
            "--height" => {
                if let Some(value) = args.next().and_then(|v| v.parse().ok()) {
                    height = value;
                }
            }
            "--time" => {
                if let Some(value) = args.next().and_then(|v| v.parse().ok()) {
                    time = value;
                }
            }
            "--item" => match args.next().as_deref().and_then(|value| {
                let (slot, hash) = value.split_once('=')?;
                Some((slot.to_owned(), hash.parse().ok()?))
            }) {
                Some(item) => items.push(item),
                None => eprintln!("ignored --item: expected SLOT=HASH"),
            },
            "--no-iridescence" => iridescence = false,
            "--windowed" => windowed = true,
            "--no-studio" => studio = false,
            "--no-self-shadow" => self_shadow = false,
            "--no-ssao" => ssao = false,
            "--offline" => offline = true,
            "--store-stats" => store_stats = true,
            "--refresh-catalog" => refresh_catalog = true,
            "--ui-fold" => ui_fold = true,
            "--ui-settings" => ui_settings = true,
            "--ui-picker" => ui_picker = true,
            "--ui-filters" => {
                ui_picker = true;
                ui_filters = true;
            }
            "--ui-pose" => ui_pose = true,
            "--ui-joint" => ui_joint = true,
            "--ui-hover" => {
                ui_hover = true;
                ui_picker = true;
            }
            "--ui-perf" => ui_perf = true,
            "--ui-download" => {
                ui_download = true;
                ui_settings = true;
            }
            "--data-dir" => data_dir = args.next(),
            "--ui-size" => {
                if let Some(value) = args.next() {
                    let mut parts = value.split(['x', 'X']);
                    let width = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1600);
                    let height = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1000);
                    ui_size = (width, height);
                }
            }
            "--clip" => clip = args.next(),
            "--debug-batches" => debug_batches = args.next(),
            "--debug-ids" => debug_ids = args.next(),
            "--effects" => effects = true,
            "--verbose" => verbose = true,
            "--quiet" => verbose = false,
            "--game-shaders" => game_shaders = true,
            "--no-game-shaders" => game_shaders = false,
            "--gpui-probe" => gpui_probe = true,
            "--ui-selftest" => ui_selftest = true,
            "--ui" => ui = true,
            "--export-glb" => export_glb = args.next(),
            "--bridge-bench" => {
                // WxH:N
                if let Some(value) = args.next() {
                    let mut parts = value.split(['x', ':']);
                    let width = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1600);
                    let height = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1000);
                    let frames = parts.next().and_then(|v| v.parse().ok()).unwrap_or(30);
                    bridge_bench = Some((width, height, frames));
                }
            }
            "--weapon" => {
                // A hash or nothing (the default rifle); anything else is
                // the next flag, which the loop still has to see.
                let mut hash = item::default_weapon();
                match args.next() {
                    Some(value) if value.starts_with("--") => pending = Some(value),
                    Some(value) => hash = value.parse().unwrap_or(hash),
                    None => {}
                }
                weapon = Some(hash);
            }
            other => eprintln!("ignored argument: {other}"),
        }
    }
    Args {
        class,
        shader,
        origin,
        snapshot: snapshot.map(|path| (path, width, height)),
        time,
        items,
        iridescence,
        windowed,
        studio,
        clip,
        debug_batches,
        debug_ids,
        weapon,
        gpui_probe,
        bridge_bench,
        ui_selftest,
        ui,
        export_glb,
        effects,
        game_shaders,
        verbose,
        self_shadow,
        ssao,
        offline,
        data_dir,
        ui_size,
        store_stats,
        refresh_catalog,
        ui_fold,
        ui_settings,
        ui_download,
        ui_picker,
        ui_filters,
        ui_pose,
        ui_hover,
        ui_joint,
        ui_perf,
    }
}
