//! Native shell proof of concept: winit window + wgpu renderer showing a
//! full Destiny armor set (five slots) dyed by a shader, decoded by the
//! workspace's `tgx` and `viewer` crates.
//!
//! Usage:
//!   cargo run -p native-poc -- [--class titan|hunter|warlock] [--shader HASH] [--origin URL]
//!     [--item SLOT=HASH]... [--no-iridescence] [--no-studio] [--windowed] [--clip NAME]
//!     [--no-self-shadow] [--no-ssao]
//!   cargo run -p native-poc -- --debug-batches DIR [--class C] [--clip NAME] [--time S]
//!   cargo run -p native-poc -- --debug-ids DIR [--class C] [--clip NAME] [--time S]
//!   cargo run -p native-poc -- --weapon [HASH] [--class C] [--clip NAME] [--time S]
//!   cargo run -p native-poc -- --effects [--class C] [--weapon]
//!   cargo run -p native-poc -- [--no-game-shaders] [--verbose] [--snapshot PATH]
//!   cargo run -p native-poc -- --snapshot out.png [--width N] [--height N] [--time SECONDS]
//!     [--item SLOT=HASH]... [--no-iridescence]
//!   cargo run -p native-poc -- --store-stats [--data-dir DIR]
//!     Global: [--offline] [--data-dir DIR] — the local asset store.
//!
//! Window controls: drag to orbit, wheel to zoom, R reset, Space toggles
//! auto-rotation, Esc quits.

mod catalog;
mod export;
mod game;
mod glyph;
mod gpu;
mod item;
mod log;
mod math;
mod panel;
mod settings;
mod shell;
mod ssao;
mod store;
mod studio;
mod ui;

use std::error::Error;
use std::process::ExitCode;

use glubus_ui::gpui::tokens;

struct Args {
    class: String,
    shader: u32,
    origin: String,
    snapshot: Option<(String, u32, u32)>,
    /// Seconds of dye animation to render at; the window keeps its own clock.
    time: f32,
    /// Slot name → catalog hash, replacing what the catalog would pick.
    items: Vec<(String, u32)>,
    iridescence: bool,
    /// Start the window visible and focused; it starts minimized otherwise.
    windowed: bool,
    /// Draw the studio (probe, floor, backdrop) around the guardian.
    studio: bool,
    /// Clip to play on the skeleton; the bind pose when absent.
    clip: Option<String>,
    /// Write one frame per batch and the audit table here.
    debug_batches: Option<String>,
    /// Write the flat batch id maps (bind and `time`) here.
    debug_ids: Option<String>,
    /// A weapon in the right hand: a catalog hash, or the default rifle.
    weapon: Option<u32>,
    /// Open a hidden GPUI window and quit: the crate's feasibility probe.
    gpui_probe: bool,
    /// Measure the GPUI bridge's readback: width, height, frames.
    bridge_bench: Option<(u32, u32, u32)>,
    /// Drive the panel's actions through the real catalog and renderer, no
    /// window, and write the assertions.
    ui_selftest: bool,
    /// The GPUI shell: the only path that opens a window.
    ui: bool,
    /// One glTF mesh per batch, bind pose or posed at `--time`.
    export_glb: Option<String>,
    /// Print the game effect inventory of the loaded items and stop.
    effects: bool,
    /// Draw the parts whose table entry has a program with it.
    game_shaders: bool,
    /// Print the diagnostic lines.
    verbose: bool,
    /// The armour's own key-light shadow.
    self_shadow: bool,
    /// Screen-space ambient occlusion.
    ssao: bool,
    /// The local asset store, read before the network; `--offline` makes a
    /// miss an error.
    offline: bool,
    /// The store's data directory (`%LOCALAPPDATA%/dfl/native` by default).
    data_dir: Option<String>,
    /// The shell window's size, in logical pixels.
    ui_size: (u32, u32),
    /// Print what the local store holds and stop.
    store_stats: bool,
    /// Refresh the catalog snapshot and print the version gate's line, then stop.
    refresh_catalog: bool,
    /// Open the shell's phone layout folded (the `--ui-fold` harness flag).
    ui_fold: bool,
    /// Open the shell with its Settings panel showing (a capture flag).
    ui_settings: bool,
    /// Open Settings and start "Download all" (a capture flag).
    ui_download: bool,
    /// Open the helmet's shader picker, its filter menu, or the Pose tab
    /// (capture flags).
    ui_picker: bool,
    ui_filters: bool,
    ui_pose: bool,
    /// Open the picker with the hover card on its first tile (capture).
    ui_hover: bool,
    /// Turn a joint on the stage and show the handles (capture).
    ui_joint: bool,
    /// Measure the stage's frame times: drag p50/p95, the release's refine
    /// and click-to-image, at 1600×1000 and 900×1000.
    ui_perf: bool,
}

fn glsl_probe_paths() -> Option<(String, String)> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--glsl-probe" {
            return Some((args.next()?, args.next()?));
        }
    }
    None
}

fn parse_args() -> Args {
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

fn run() -> Result<(), Box<dyn Error>> {
    let args = parse_args();
    let dir = args
        .data_dir
        .as_deref()
        .map_or_else(store::default_dir, std::path::PathBuf::from);
    let store = store::Store::open(&dir, args.offline)?;
    let net = store::Net::new(store);
    store::init(net);
    if args.refresh_catalog {
        let refresh = catalog::refresh(&args.origin, &args.class, &dir, args.offline)?;
        println!("{}", catalog::report(&refresh));
        println!(
            "snapshot: {} bytes, {} network requests",
            catalog::Snapshot::bytes(&dir),
            store::net()
                .attempts
                .load(std::sync::atomic::Ordering::Relaxed)
        );
        return Ok(());
    }
    if args.store_stats {
        let info = settings::StoreInfo::read(&store::net().store)?;
        println!(
            "store: {} files, {} bytes ({:.1} MiB) in {}",
            info.files,
            info.bytes,
            info.bytes as f64 / 1_048_576.0,
            info.path
        );
        for (category, files, bytes) in &info.categories {
            println!(
                "  {}: {files} files, {bytes} B ({:.1} MiB)",
                category.label(),
                *bytes as f64 / 1_048_576.0
            );
        }
        return Ok(());
    }
    log::set_verbose(
        args.verbose || args.debug_batches.is_some() || args.debug_ids.is_some() || args.effects,
    );
    // The shell shows the guardian's weapon as the web does: the default
    // rifle when the command line names none. The rig loads with it, so the
    // weapon hangs on the grip bone instead of the origin.
    let want_weapon = args.weapon.or_else(|| args.ui.then(item::default_weapon));
    let scene = item::load(
        &args.class,
        args.shader,
        &args.origin,
        &args.items,
        args.iridescence,
        args.clip.as_deref(),
        want_weapon.is_some(),
        args.game_shaders,
        args.debug_batches.is_some() || args.debug_ids.is_some() || args.effects,
    )?;
    let mut scene = scene;
    if let Some(hash) = want_weapon {
        let table = scene.table.clone().unwrap_or_default();
        item::load_weapon(
            hash,
            args.shader,
            &args.origin,
            &mut scene,
            &table,
            args.effects,
        )?;
    }
    if args.effects {
        return Ok(());
    }
    if let Some(path) = &args.export_glb {
        let written = export::write_glb(&scene, args.time, path)?;
        let read = export::read_glb(path)?;
        eprintln!(
            "export: {path} — {} meshes, {} triangles, {} vertices, {} KiB, {} pose, bbox {:?}..{:?}",
            written.meshes,
            written.triangles,
            written.vertices,
            written.bytes / 1024,
            if written.posed { "posed" } else { "bind" },
            written.low.map(|v| (v * 1000.0).round() / 1000.0),
            written.high.map(|v| (v * 1000.0).round() / 1000.0),
        );
        eprintln!(
            "export: re-read — {} meshes, {} triangles, {} vertices, bbox {:?}..{:?}",
            read.meshes,
            read.triangles,
            read.vertices,
            read.low.map(|v| (v * 1000.0).round() / 1000.0),
            read.high.map(|v| (v * 1000.0).round() / 1000.0),
        );
        return Ok(());
    }
    if args.ui_perf {
        return perf(&scene);
    }
    if args.ui {
        // `--ui` is the only path that opens a window: hidden and inactive
        // unless `--windowed` asked for it. The panel starts with what the
        // scene wears, icons included, so the tiles are never empty.
        let panel = panel::Panel::new(
            &args.class,
            Vec::new(),
            Some(panel::Entry {
                hash: args.shader,
                name: "3 Connections".to_owned(),
                icon: None,
                ..panel::Entry::default()
            }),
            std::array::from_fn(|_| None),
        );
        // The panel's preference decides whether the version is checked at
        // launch; a check is still one press away in Settings.
        if settings::Preferences::load(&dir).auto_check {
            let refresh = catalog::refresh(&args.origin, &args.class, &dir, args.offline)?;
            eprintln!("{}", catalog::report(&refresh));
        }
        let snapshot = catalog::Snapshot::load(&dir).map(std::sync::Arc::new);
        let mut panel = panel;
        panel.phone_folded = args.ui_fold;
        let start = ui::StartState {
            settings: args.ui_settings,
            download: args.ui_download,
            picker: args.ui_picker.then_some(panel::Target {
                slot: Some(0),
                kind: dfl_types::outfit::Kind::Shader,
            }),
            filters: args.ui_filters,
            pose_tab: args.ui_pose,
            hover: args.ui_hover,
            joint: args.ui_joint,
        };
        return ui::run(
            scene,
            panel,
            store::net().clone(),
            snapshot,
            args.windowed,
            args.ui_size,
            start,
        );
    }
    if args.ui_selftest {
        return selftest(&args);
    }
    if let Some((width, height, frames)) = args.bridge_bench {
        let camera = math::Camera::framing(scene.min, scene.max);
        return gpu::bridge_bench(
            &scene,
            &camera,
            width,
            height,
            frames,
            args.studio,
            args.self_shadow,
            args.ssao,
        );
    }
    if args.gpui_probe {
        // A GPUI window that never shows and never takes focus: the probe
        // proves the crate builds and its platform starts on this machine.
        struct Root;
        impl gpui::Render for Root {
            fn render(
                &mut self,
                _window: &mut gpui::Window,
                _cx: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                gpui::div()
            }
        }
        use gpui::AppContext as _;
        let started = std::time::Instant::now();
        let probe = move |cx: &mut gpui::App| {
            let options = gpui::WindowOptions {
                show: false,
                focus: false,
                ..Default::default()
            };
            // Never activated: `cx.activate(false)` is not called, and the
            // window itself asks for no focus.
            let opened = cx.open_window(options, |_window, cx| cx.new(|_| Root));
            eprintln!("gpui: platform up in {:?}", started.elapsed());
            let _ = &opened;
            cx.quit();
        };
        gpui_platform::application().run(probe);
        eprintln!("gpui: probe done in {:?}", started.elapsed());
        return Ok(());
    }
    if let Some((input, output)) = glsl_probe_paths() {
        let source = std::fs::read_to_string(&input)?;
        let mut frontend = naga::front::glsl::Frontend::default();
        let options = naga::front::glsl::Options {
            stage: naga::ShaderStage::Fragment,
            defines: Default::default(),
        };
        let module = frontend
            .parse(&options, &source)
            .map_err(|error| format!("glsl: {error:?}"))?;
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        let info = validator
            .validate(&module)
            .map_err(|error| format!("validate: {error:?}"))?;
        let wgsl =
            naga::back::wgsl::write_string(&module, &info, naga::back::wgsl::WriterFlags::empty())?;
        std::fs::write(&output, &wgsl)?;
        eprintln!("wgsl written to {output} ({} bytes)", wgsl.len());
        return Ok(());
    }
    if let Some(dir) = &args.debug_ids {
        let camera = math::Camera::framing(scene.min, scene.max);
        let (width, height) = args
            .snapshot
            .as_ref()
            .map_or((900, 1100), |(_, w, h)| (*w, *h));
        return gpu::debug_ids(
            &scene,
            &camera,
            width,
            height,
            args.time,
            args.studio,
            args.self_shadow,
            args.ssao,
            dir,
        );
    }
    if let Some(dir) = &args.debug_batches {
        let camera = math::Camera::framing(scene.min, scene.max);
        let (width, height) = args
            .snapshot
            .as_ref()
            .map_or((900, 1100), |(_, w, h)| (*w, *h));
        return gpu::debug_batches(
            &scene,
            &camera,
            width,
            height,
            args.time,
            args.studio,
            args.self_shadow,
            args.ssao,
            dir,
        );
    }
    match args.snapshot {
        Some((path, width, height)) => {
            let camera = math::Camera::framing(scene.min, scene.max);
            gpu::snapshot(
                &scene,
                &camera,
                width,
                height,
                args.time,
                args.studio,
                args.self_shadow,
                args.ssao,
                &path,
            )
        }
        None => shell::run(
            scene,
            args.windowed,
            args.studio,
            args.self_shadow,
            args.ssao,
        ),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// One catalog page of the panel's entries, through the local store.
fn catalog(origin: &str, query: &str) -> Vec<panel::Entry> {
    panel::fetch(origin, query)
}

/// A short hash of a file, for the frame before/after a reload.
fn file_hash(path: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    if let Ok(bytes) = std::fs::read(path) {
        for byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x100_0000_01b3);
        }
    }
    hash
}

/// The stage's frame cost, measured: a drag renders at half resolution, the
/// release refines at full, and the click reload's image is timed from the
/// press. No window; the same GPU path the shell uses.
fn perf(scene: &item::Scene) -> Result<(), Box<dyn Error>> {
    let net = store::net().clone();
    let percentile = |mut times: Vec<f64>, share: f64| -> f64 {
        if times.is_empty() {
            return 0.0;
        }
        times.sort_by(f64::total_cmp);
        let at = ((times.len() as f64 - 1.0) * share).round() as usize;
        times[at]
    };
    for (window_w, window_h) in [(1600u32, 1000u32), (900, 1000)] {
        let layout = panel::layout(window_w as f32, window_h as f32, [false; 2]);
        let size = [layout.stage.width().max(1.0) as u32, window_h];
        let mut shell = ui::Shell::new(
            net.clone(),
            panel::Panel::new("titan", Vec::new(), None, std::array::from_fn(|_| None)),
        )
        .with_scene(scene.clone());
        let _ = shell.stage_image(size);
        let _ = shell.take_stage_redraw();
        shell.begin_drag();
        let mut frames = Vec::with_capacity(60);
        for _ in 0..60 {
            shell.drag(6.0, 1.0);
            let started = std::time::Instant::now();
            if shell.stage_image(size).is_none() {
                break;
            }
            frames.push(started.elapsed().as_secs_f64() * 1e3);
        }
        let (p50, p95) = (
            percentile(frames.clone(), 0.50),
            percentile(frames.clone(), 0.95),
        );
        let half = shell.last_frame_size();
        shell.end_drag();
        let started = std::time::Instant::now();
        let refined = shell.stage_image(size);
        let refine_ms = started.elapsed().as_secs_f64() * 1e3;
        let full = shell.last_frame_size();
        // Click-to-image: pick the next helmet, load it, wait for the image.
        let entries: Vec<panel::Entry> = scene
            .worn
            .iter()
            .flatten()
            .map(|worn| panel::Entry {
                hash: worn.hash,
                name: worn.name.clone(),
                icon: worn.icon.clone(),
                ..panel::Entry::default()
            })
            .collect();
        let mut click_ms = f64::NAN;
        if entries.len() > 1 {
            shell.click_slot(0);
            shell.set_entries(0, entries.clone());
            let before = shell.stage_image(size).map(|image| {
                image.as_bytes(0).map_or(0, |bytes| {
                    bytes.iter().step_by(31).map(|b| u64::from(*b)).sum()
                })
            });
            let started = std::time::Instant::now();
            if shell.click_entry(1) && shell.begin_reload().is_some() {
                while started.elapsed().as_secs_f32() < 60.0 {
                    if shell.poll_reload().is_some() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                let after = shell.stage_image(size).map(|image| {
                    image.as_bytes(0).map_or(0, |bytes| {
                        bytes.iter().step_by(31).map(|b| u64::from(*b)).sum()
                    })
                });
                if after.is_some() && after != before {
                    click_ms = started.elapsed().as_secs_f64() * 1e3;
                }
            }
        }
        // Idle: nothing is owed, so no stage frame is rendered at all.
        let idle_redraws = shell.take_stage_redraw();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let idle_redraws = idle_redraws || shell.take_stage_redraw();
        println!(
            "perf {window_w}x{window_h}: stage {}x{}, drag p50 {p50:.2} ms, p95 {p95:.2} ms ({} frames, half {}x{}), refine {refine_ms:.2} ms (full {}x{}), click-to-image {click_ms:.1} ms, idle redraws {}, refined {}",
            size[0],
            size[1],
            frames.len(),
            half[0],
            half[1],
            full[0],
            full[1],
            u8::from(idle_redraws),
            u8::from(refined.is_some()),
        );
    }
    Ok(())
}

/// The panel driven end to end with no window: the catalog fills it, the
/// renderer proves a reload changed the frame, and the layout function
/// proves the rail never covers the stage.
fn selftest(args: &Args) -> Result<(), Box<dyn Error>> {
    let dir = "target/native-poc/after12";
    std::fs::create_dir_all(dir)?;
    let mut log: Vec<String> = Vec::new();
    let mut bounds: Vec<String> = Vec::new();
    let mut pass = 0usize;
    let mut fail = 0usize;
    let mut check = |log: &mut Vec<String>, name: &str, ok: bool, detail: &str| {
        if ok {
            pass += 1;
        } else {
            fail += 1;
        }
        log.push(format!(
            "{:<44} {} {}",
            name,
            if ok { "PASS" } else { "FAIL" },
            detail
        ));
    };
    let origin = args.origin.trim_end_matches('/').to_owned();
    // The panel, fed by the real catalog.
    let shaders = catalog(&origin, "kind=shader&page_size=100");
    let current_shader = panel::Entry {
        hash: args.shader,
        name: "3 Connections".to_owned(),
        icon: None,
        ..panel::Entry::default()
    };
    let mut board = panel::Panel::new(
        &args.class,
        shaders.clone(),
        Some(current_shader.clone()),
        std::array::from_fn(|_| None),
    );
    board.slots[0] = Some(panel::Entry {
        hash: 0,
        name: "(catalog default)".to_owned(),
        icon: None,
        ..panel::Entry::default()
    });
    let mut slots: [Vec<panel::Entry>; 5] = std::array::from_fn(|_| Vec::new());
    for (index, slot) in panel::SLOTS.iter().enumerate() {
        slots[index] = catalog(
            &origin,
            &format!(
                "kind=armor&class={}&slot={slot}&page_size=100&exotic=false",
                args.class
            ),
        );
    }
    check(
        &mut log,
        "catalog: every slot has entries",
        slots.iter().all(|list| !list.is_empty()),
        &format!("{:?}", slots.iter().map(Vec::len).collect::<Vec<_>>()),
    );
    // The shader search.
    let before = board.filtered_shaders().len();
    board.set_filter("photo");
    let after = board.filtered_shaders().len();
    check(
        &mut log,
        "search: \"photo\" drops the shader list",
        after < before,
        &format!("{before} -> {after}"),
    );
    let switched = board.set_class(&args.class);
    check(
        &mut log,
        "class: the same class is not a reload, another is",
        !switched && board.set_class("hunter") && board.class == "hunter",
        &format!("{} -> hunter", args.class),
    );
    board.set_class(&args.class);
    board.set_filter("");
    let picked_shader = board.set_shader(args.shader);
    check(
        &mut log,
        "search: the worn shader can be picked from the list",
        picked_shader.is_some(),
        &format!("{:#x}", args.shader),
    );
    // Equip: the first helmet that is not the current one, then reload.
    board.open_slot(0, slots[0].clone());
    // The default load already wears the catalog's first helmet; equip the
    // next one so the reload has something to change.
    // A helmet of another model: the AION ornaments share the base item's
    // mesh and the shader's dyes, so they would render the same frame.
    let default_helmet = slots[0][0].hash;
    let pick = slots[0]
        .iter()
        .find(|entry| entry.hash != default_helmet && !entry.name.starts_with("AION"))
        .cloned()
        .unwrap_or_else(|| slots[0][0].clone());
    let outfit = board
        .equip(0, pick.hash)
        .ok_or("the helmet list did not take")?;
    let before_scene = item::load(
        &args.class,
        args.shader,
        &args.origin,
        &[],
        args.iridescence,
        None,
        false,
        args.game_shaders,
        false,
    )?;
    let camera = math::Camera::framing(before_scene.min, before_scene.max);
    gpu::snapshot(
        &before_scene,
        &camera,
        400,
        500,
        0.0,
        args.studio,
        args.self_shadow,
        args.ssao,
        "target/native-poc/after12/before.png",
    )?;
    let started = std::time::Instant::now();
    let after_scene = item::load(
        &args.class,
        args.shader,
        &args.origin,
        &outfit.items,
        args.iridescence,
        None,
        false,
        args.game_shaders,
        false,
    )?;
    let reload = started.elapsed();
    gpu::snapshot(
        &after_scene,
        &camera,
        400,
        500,
        0.0,
        args.studio,
        args.self_shadow,
        args.ssao,
        "target/native-poc/after12/after.png",
    )?;
    let (old, new) = (
        file_hash("target/native-poc/after12/before.png"),
        file_hash("target/native-poc/after12/after.png"),
    );
    check(
        &mut log,
        "equip: the helmet changed and the frame with it",
        pick.hash != 0 && old != new,
        &format!(
            "helmet {:#x} (\"{}\"), frame {old:016x} -> {new:016x}, reload {:.2} s",
            pick.hash,
            pick.name,
            reload.as_secs_f32()
        ),
    );
    let reload_before = item::load(
        &args.class,
        args.shader,
        &args.origin,
        &[],
        args.iridescence,
        None,
        false,
        args.game_shaders,
        false,
    )?;
    // The same equip through the shell's click, counted.
    let mut clicks = ui::Shell::new(
        store::net().clone(),
        panel::Panel::new(
            &args.class,
            shaders.clone(),
            Some(current_shader.clone()),
            std::array::from_fn(|_| None),
        ),
    );
    clicks.click_slot(0);
    clicks.set_entries(0, slots[0].clone());
    let entry_index = slots[0]
        .iter()
        .position(|entry| entry.hash == pick.hash)
        .unwrap_or(0);
    let clicked = clicks.click_entry(entry_index) && clicks.reloads() == 1;
    check(
        &mut log,
        "click: the ornament row equips and asks one reload",
        clicked,
        &format!(
            "entry {entry_index} (\"{}\"), reloads {}",
            pick.name,
            clicks.reloads()
        ),
    );
    let mut random_clicks = ui::Shell::new(
        store::net().clone(),
        panel::Panel::new(
            &args.class,
            shaders.clone(),
            Some(current_shader.clone()),
            std::array::from_fn(|_| None),
        ),
    );
    let random_ok = random_clicks.click_random(slots.clone(), 11) && random_clicks.reloads() == 1;
    let filled = random_clicks
        .panel
        .slots
        .iter()
        .filter(|slot| slot.is_some())
        .count();
    check(
        &mut log,
        "click: Random look fills five slots with one reload",
        random_ok && filled == 5,
        &format!("{filled} slots, reloads {}", random_clicks.reloads()),
    );
    // The wired path: a click on an entry row reloads the stage, and the
    // image the stage element draws changes with it.
    let mut wired = ui::Shell::new(
        store::net().clone(),
        panel::Panel::new(
            &args.class,
            shaders.clone(),
            Some(current_shader.clone()),
            std::array::from_fn(|_| None),
        ),
    )
    .with_scene(reload_before);
    let size = [320u32, 200u32];
    let image_before = wired.stage_image(size).map(|image| {
        image.as_bytes(0).map_or(0, |bytes| {
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            for byte in bytes {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x100_0000_01b3);
            }
            hash
        })
    });
    wired.click_slot(0);
    wired.set_entries(0, slots[0].clone());
    let wired_index = slots[0]
        .iter()
        .position(|entry| entry.hash == pick.hash)
        .unwrap_or(0);
    wired.click_entry(wired_index);
    let status = wired.start_reload();
    let image_after = wired.stage_image(size).map(|image| {
        image.as_bytes(0).map_or(0, |bytes| {
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            for byte in bytes {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x100_0000_01b3);
            }
            hash
        })
    });
    check(
        &mut log,
        "click: the wired reload swaps the stage image",
        image_before.is_some_and(|before| before != 0)
            && image_after.is_some_and(|after| after != 0)
            && image_before != image_after,
        &format!(
            "helmet {:#x}, image {:?} -> {:?}, {status:?}",
            pick.hash,
            image_before.map(|hash| format!("{hash:016x}")),
            image_after.map(|hash| format!("{hash:016x}"))
        ),
    );
    // The click no longer waits for the load: `begin_reload` returns at
    // once, the thread runs, and the poll installs it.
    let async_scene = item::load(
        &args.class,
        args.shader,
        &args.origin,
        &[],
        args.iridescence,
        None,
        false,
        args.game_shaders,
        false,
    )?;
    let mut async_shell = ui::Shell::new(
        store::net().clone(),
        panel::Panel::new(
            &args.class,
            shaders.clone(),
            Some(current_shader.clone()),
            std::array::from_fn(|_| None),
        ),
    )
    .with_scene(async_scene);
    async_shell.click_slot(0);
    async_shell.set_entries(0, slots[0].clone());
    async_shell.click_entry(entry_index);
    let click_blocked = std::time::Instant::now();
    let started = async_shell.begin_reload();
    let click_ms = click_blocked.elapsed().as_secs_f64() * 1e3;
    // A click while one is in flight does not start a second load: it stays
    // owed and starts when the first lands.
    async_shell.click_random(slots.clone(), 3);
    let queued = async_shell.begin_reload().is_none();
    let wait = std::time::Instant::now();
    let mut installed = None;
    while wait.elapsed().as_secs_f32() < 60.0 && async_shell.is_loading() {
        match async_shell.poll_reload() {
            Some(status) => installed = Some(status),
            None => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    }
    let total_s = wait.elapsed().as_secs_f32();
    check(
        &mut log,
        "reload: the click returns at once, the load finishes later",
        started.is_some() && queued && click_ms < 50.0 && installed.is_some(),
        &format!("click {click_ms:.3} ms, loads {total_s:.1} s, {installed:?}"),
    );
    check(
        &mut log,
        "reload: a click during a load runs once that load lands",
        !async_shell.is_loading()
            && async_shell.take_reload().is_none()
            && installed
                .as_deref()
                .is_some_and(|status| status != "loading…"),
        "nothing owed, nothing loading, the last outfit landed",
    );
    // The cache: a first load goes to the network, the same outfit again
    // installs from memory, and coming back to it later still hits.
    let mut cached_shell = ui::Shell::new(
        store::net().clone(),
        panel::Panel::new(
            &args.class,
            shaders.clone(),
            Some(current_shader.clone()),
            std::array::from_fn(|_| None),
        ),
    );
    let miss_started = std::time::Instant::now();
    cached_shell.click_class(1);
    cached_shell.begin_reload();
    let mut installed = None;
    while installed.is_none() && miss_started.elapsed().as_secs_f32() < 60.0 {
        installed = cached_shell.poll_reload();
        if installed.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    }
    let miss_ms = miss_started.elapsed().as_secs_f64() * 1e3;
    let image_first = cached_shell.stage_image([320, 200]).map(|image| {
        image.as_bytes(0).map_or(0, |bytes| {
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            for byte in bytes {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x100_0000_01b3);
            }
            hash
        })
    });
    // The same outfit again: a cache hit. The hit now puts the scene on the stage's device (its textures), which the miss also pays.
    let hit_started = std::time::Instant::now();
    let status = cached_shell.reload_current();
    let hit_ms = hit_started.elapsed().as_secs_f64() * 1e3;
    let image_second = cached_shell.stage_image([320, 200]).map(|image| {
        image.as_bytes(0).map_or(0, |bytes| {
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            for byte in bytes {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x100_0000_01b3);
            }
            hash
        })
    });
    check(
        &mut log,
        "cache: the same outfit loads from memory",
        status
            .as_deref()
            .is_some_and(|text| text.starts_with("cached"))
            && hit_ms < miss_ms
            && image_first.is_some()
            && image_first == image_second,
        &format!(
            "miss {miss_ms:.0} ms, hit {hit_ms:.2} ms, {status:?}, image {:?}",
            image_first.map(|hash| format!("{hash:016x}"))
        ),
    );
    // Another outfit, then back: still a hit, and the LRU kept both.
    cached_shell.click_class(0);
    if cached_shell.begin_reload().is_some() {
        let mut other = None;
        let started = std::time::Instant::now();
        while other.is_none() && started.elapsed().as_secs_f32() < 60.0 {
            other = cached_shell.poll_reload();
            if other.is_none() {
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
        }
    }
    cached_shell.click_class(1);
    let back = cached_shell.begin_reload();
    let (hits, misses, kept) = cached_shell.cache_stats();
    check(
        &mut log,
        "cache: after another outfit and back, still a hit",
        back.as_deref()
            .is_some_and(|text| text.starts_with("cached"))
            && kept == 2,
        &format!("{back:?}, {hits} hits, {misses} misses, {kept}/8 kept"),
    );
    // Random look over the five real lists.
    let old_slots: Vec<Option<u32>> = board
        .slots
        .iter()
        .map(|slot| slot.as_ref().map(|entry| entry.hash))
        .collect();
    let random = board.random_look(slots.clone(), 7);
    let changed = random
        .items
        .iter()
        .zip(&old_slots)
        .filter(|((_, hash), old)| Some(*hash) != **old)
        .count();
    check(
        &mut log,
        "random look: five slots changed",
        changed == 5,
        &random
            .items
            .iter()
            .zip(&old_slots)
            .map(|((slot, hash), old)| format!("{slot} {:#x}->{:#x}", old.unwrap_or(0), hash))
            .collect::<Vec<_>>()
            .join(", ")
            .to_string(),
    );
    check(
        &mut log,
        "random look: one shader for all",
        random.shader == board.shader.as_ref().map(|entry| entry.hash),
        &format!("shader {:#x}", random.shader.unwrap_or(0)),
    );
    // The web editor's three columns, at the three widths of the table.
    let narrow = panel::layout(1000.0, 800.0, [false; 2]);
    let wide = panel::layout(1600.0, 1000.0, [false; 2]);
    check(
        &mut log,
        "layout: 300/928/300 at 1600, 300/328/300 at 1000",
        (wide.left.width(), wide.stage.width(), wide.right.width()) == (300.0, 928.0, 300.0)
            && (
                narrow.left.width(),
                narrow.stage.width(),
                narrow.right.width(),
            ) == (300.0, 328.0, 300.0),
        &format!(
            "1600: {:.0}/{:.0}/{:.0}, 1000: {:.0}/{:.0}/{:.0}",
            wide.left.width(),
            wide.stage.width(),
            wide.right.width(),
            narrow.left.width(),
            narrow.stage.width(),
            narrow.right.width()
        ),
    );
    let phone = panel::layout(390.0, 844.0, [false; 2]);
    check(
        &mut log,
        "layout: the phone stacks the stage, the tabs and one column",
        !phone.wide
            && (phone.phone_stage_y.0 - 65.0).abs() < 1e-3
            && (phone.phone_stage_y.1 - 529.2).abs() < 0.01
            && (phone.phone_tabs_y.1 - phone.phone_tabs_y.0 - 36.0).abs() < 1e-3,
        &format!(
            "stage {:.0}..{:.0}, tabs {:.0}..{:.0}, panel {:.0}..{:.0}",
            phone.phone_stage_y.0,
            phone.phone_stage_y.1,
            phone.phone_tabs_y.0,
            phone.phone_tabs_y.1,
            phone.phone_panel_y.0,
            phone.phone_panel_y.1
        ),
    );
    // The stage the bridge would hand GPUI: rendered at the stage rect,
    // read back, and BGRA-ordered, with real content.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let stage_width = wide.stage.width().max(1.0) as u32;
    let stage_height = 1000;
    gpu::snapshot(
        &before_scene,
        &camera,
        stage_width,
        stage_height,
        0.0,
        args.studio,
        args.self_shadow,
        args.ssao,
        "target/native-poc/after12/stage.png",
    )?;
    let stage_png = image::open("target/native-poc/after12/stage.png")?.to_rgba8();
    let pixels: Vec<[u8; 4]> = stage_png
        .pixels()
        .map(|pixel| [pixel[2], pixel[1], pixel[0], 255])
        .collect();
    let distinct = {
        let mut seen = std::collections::HashSet::new();
        for pixel in pixels.iter().step_by(97) {
            seen.insert(*pixel);
        }
        seen.len()
    };
    let size_ok = stage_png.width() == stage_width && stage_png.height() == stage_height;
    check(
        &mut log,
        "stage: BGRA of the stage rect has content",
        size_ok && distinct > 64,
        &format!(
            "{stage_width}x{stage_height}, {} KiB, {distinct} distinct sampled colours",
            pixels.len() / 1024
        ),
    );
    let stage_size = [640u32, 320u32];
    // The stage image, by the facts that hold: two renders of the same
    // scene at the same size are byte-identical (determinism), and the
    // image the element draws is that size and not a flat colour.
    let bgra = {
        let mut swizzled = Vec::new();
        for _ in 0..2 {
            swizzled.push(gpu::stage_bytes(&after_scene, &camera, stage_size)?);
        }
        swizzled
    };
    let (first_hash, second_hash) = {
        let hash = |bytes: &[u8]| {
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            for byte in bytes {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x100_0000_01b3);
            }
            hash
        };
        (hash(&bgra[0]), hash(&bgra[1]))
    };
    let element_shell = item::load(
        &args.class,
        args.shader,
        &args.origin,
        &[],
        args.iridescence,
        None,
        false,
        args.game_shaders,
        false,
    )?;
    let mut shell = ui::Shell::new(
        store::net().clone(),
        panel::Panel::new(&args.class, Vec::new(), None, std::array::from_fn(|_| None)),
    )
    .with_scene(element_shell);
    let image = shell.stage_image(stage_size);
    let (element_size, element_distinct) = image
        .as_ref()
        .and_then(|image| image.as_bytes(0))
        .map_or((0, 0), |bytes| {
            let mut seen = std::collections::HashSet::new();
            for pixel in bytes.as_chunks::<4>().0.iter().step_by(97) {
                seen.insert([pixel[0], pixel[1], pixel[2]]);
            }
            (bytes.len() / 4, seen.len())
        });
    check(
        &mut log,
        "stage: two renders of one scene are identical, the image is not flat",
        first_hash == second_hash
            && element_size == (stage_size[0] * stage_size[1]) as usize
            && element_distinct > 64,
        &format!(
            "offscreen {first_hash:016x} == {second_hash:016x}, image {element_size} px, {element_distinct} sampled colours"
        ),
    );
    // The shell's redraw counter: one stage render per change, none idle.
    let mut shell = ui::Shell::new(
        store::net().clone(),
        panel::Panel::new(&args.class, Vec::new(), None, std::array::from_fn(|_| None)),
    );
    let first = shell.take_stage_redraw();
    let idle_a = shell.take_stage_redraw();
    let idle_b = shell.take_stage_redraw();
    check(
        &mut log,
        "stage: one redraw on change, zero while idle",
        first && !idle_a && !idle_b && shell.redraws() == 1,
        &format!("redraws {}", shell.redraws()),
    );
    // Typing into the filter must not move the camera.
    let yaw = camera.yaw;
    board.set_filter("photo");
    let typed = board.filtered_shaders().len();
    board.set_filter("");
    check(
        &mut log,
        "typing: the filter narrows and the camera stays",
        typed < shaders.len() && (camera.yaw - yaw).abs() < f32::EPSILON,
        &format!(
            "{} -> {typed} shaders, yaw {yaw:.4} -> {:.4}",
            shaders.len(),
            camera.yaw
        ),
    );
    // The layout table's widths, as the shell lays them out.
    for width in [1600.0f32, 1000.0] {
        let layout = panel::layout(width, 1000.0, [false; 2]);
        for (name, rect) in [
            ("armor", layout.left),
            ("stage", layout.stage),
            ("outfit", layout.right),
        ] {
            bounds.push(format!(
                "{width}\t{name}\t{:.0}\t{:.0}\t{:.0}",
                rect.left,
                rect.right,
                rect.width()
            ));
        }
        check(
            &mut log,
            &format!("layout: the three columns meet at {width:.0}"),
            layout.left.right + tokens::EDITOR_GAP == layout.stage.left
                && layout.stage.right + tokens::EDITOR_GAP == layout.right.left,
            &format!(
                "armor {:.0}..{:.0}, stage {:.0}..{:.0}, outfit {:.0}..{:.0}",
                layout.left.left,
                layout.left.right,
                layout.stage.left,
                layout.stage.right,
                layout.right.left,
                layout.right.right
            ),
        );
    }
    // ---- F: the drag's half-resolution frame and the release's refine ----
    let mut drag_probe = ui::Shell::new(
        store::net().clone(),
        panel::Panel::new(&args.class, Vec::new(), None, std::array::from_fn(|_| None)),
    )
    .with_scene(before_scene.clone());
    let probe_size = [320u32, 200u32];
    let _ = drag_probe.stage_image(probe_size);
    let _ = drag_probe.take_stage_redraw();
    drag_probe.begin_drag();
    drag_probe.drag(4.0, 1.0);
    let _ = drag_probe.stage_image(probe_size);
    let half = drag_probe.last_frame_size();
    drag_probe.end_drag();
    let _ = drag_probe.stage_image(probe_size);
    let full = drag_probe.last_frame_size();
    check(
        &mut log,
        "perf: a drag renders at half size, the release refines at full",
        half == [160, 100] && full == probe_size,
        &format!("drag {half:?}, release {full:?}"),
    );
    // The shader list's color families, derived from its palettes when the
    // deployed API does not send `colors` yet.
    let palette = shaders
        .iter()
        .filter(|entry| entry.palette.is_some())
        .count();
    let colored = shaders
        .iter()
        .filter(|entry| !entry.colors.is_empty())
        .count();
    let mut families = std::collections::BTreeMap::new();
    for entry in &shaders {
        for color in &entry.colors {
            *families.entry(color.as_str()).or_insert(0usize) += 1;
        }
    }
    check(
        &mut log,
        "filters: every shader palette gives its families",
        colored >= palette,
        &format!(
            "{colored}/{palette} colored of {} ({families:?})",
            shaders.len()
        ),
    );

    // ---- E: the picker's filters and sort, the pose, share and details ----
    use dfl_types::catalog::ShaderColor;
    let colored = vec![
        panel::Entry {
            hash: 0xc001,
            name: "Crimson and Coal".to_owned(),
            colors: vec![ShaderColor::Red, ShaderColor::Black],
            animated: true,
            exotic: false,
            source: Some("Eververse".to_owned()),
            ..panel::Entry::default()
        },
        panel::Entry {
            hash: 0xc002,
            name: "Blue Steel".to_owned(),
            colors: vec![ShaderColor::Blue],
            animated: false,
            exotic: true,
            source: Some("Raid".to_owned()),
            ..panel::Entry::default()
        },
        panel::Entry {
            hash: 0xc003,
            name: "Plain".to_owned(),
            ..panel::Entry::default()
        },
    ];
    let mut filters = ui::Shell::new(
        store::net().clone(),
        panel::Panel::new(&args.class, Vec::new(), None, std::array::from_fn(|_| None)),
    );
    filters.panel.open(panel::Target {
        slot: Some(0),
        kind: dfl_types::outfit::Kind::Shader,
    });
    filters.panel.set_entries(colored.clone());
    filters.panel.toggle_color(ShaderColor::Red);
    let red = filters.panel.filtered_entries().len();
    filters.panel.with_effect = true;
    let red_effect = filters.panel.filtered_entries().len();
    filters.panel.toggle_color(ShaderColor::Blue);
    let red_blue = filters.panel.filtered_entries().len();
    check(
        &mut log,
        "filters: colors AND, two at most, and the effect switch",
        red == 1 && red_effect == 1 && red_blue == 0,
        &format!("red {red}, red+effect {red_effect}, red+blue {red_blue}"),
    );
    filters.panel.clear_filters();
    filters.panel.sort = panel::Sort::Rarity;
    let rare = filters.panel.filtered_entries()[0].name.clone();
    filters.panel.sort = panel::Sort::Source;
    let sourced = filters.panel.filtered_entries()[0].name.clone();
    filters.panel.sort_reversed = true;
    let reversed = filters.panel.filtered_entries()[0].name.clone();
    check(
        &mut log,
        "sort: Name, Rarity, Source and the reverse button",
        rare == "Blue Steel" && sourced == "Crimson and Coal" && reversed == "Plain",
        &format!("rarity {rare}, source {sourced}, reversed {reversed}"),
    );
    let shared = filters.share_link();
    check(
        &mut log,
        "share: the link is the site's /look page",
        shared.starts_with(&format!("{}/look/", origin.trim_end_matches('/')))
            && shared.len() > format!("{origin}/look/").len(),
        &format!("{} chars", shared.len()),
    );
    // The details line: one request for the pick's own page.
    filters.click_slot(0);
    filters.set_entries(0, slots[0].clone());
    filters.click_entry(0);
    let detail_target = panel::Target {
        slot: Some(0),
        kind: dfl_types::outfit::Kind::Armor,
    };
    let detail_hash = filters.held_hash(detail_target).unwrap_or(0);
    let wait = std::time::Instant::now();
    while !filters.has_detail(detail_hash) && wait.elapsed().as_secs_f32() < 20.0 {
        filters.poll_workers();
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let line = filters.detail_line(detail_target);
    check(
        &mut log,
        "details: the pick's line names slot, season and owned state",
        filters.has_detail(detail_hash) && line.contains("Season") && line.contains("Owned"),
        &line,
    );
    filters.take_reload();
    // The Pose tab: presets really turn the skeleton, and a clip moves it.
    let rigged = item::load(
        &args.class,
        args.shader,
        &args.origin,
        &[],
        args.iridescence,
        None,
        true,
        args.game_shaders,
        false,
    )?;
    let mut posing = ui::Shell::new(
        store::net().clone(),
        panel::Panel::new(&args.class, Vec::new(), None, std::array::from_fn(|_| None)),
    )
    .with_scene(rigged);
    let pose_size = [300u32, 300u32];
    let hash_of = |shell: &mut ui::Shell| -> u64 {
        shell.stage_image(pose_size).map_or(0, |image| {
            image.as_bytes(0).map_or(0, |bytes| {
                let mut hash = 0xcbf2_9ce4_8422_2325u64;
                for byte in bytes.iter().step_by(3) {
                    hash ^= u64::from(*byte);
                    hash = hash.wrapping_mul(0x100_0000_01b3);
                }
                hash
            })
        })
    };
    let bind = hash_of(&mut posing);
    posing.choose_pose(dfl_types::pose::Preset::HandOnHip);
    let hip = hash_of(&mut posing);
    posing.choose_pose(dfl_types::pose::Preset::CrossedLegs);
    let crossed = hash_of(&mut posing);
    check(
        &mut log,
        "pose: presets move the stage's skeleton",
        bind != 0 && hip != bind && crossed != hip && crossed != bind,
        &format!("bind {bind:016x}, hand-on-hip {hip:016x}, crossed {crossed:016x}"),
    );
    let wave = dfl_types::motion::Animation::find("wave").expect("the wave animation");
    posing.choose_animation(wave);
    let wait = std::time::Instant::now();
    while wait.elapsed().as_secs_f32() < 60.0 && !posing.poll_animation() {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    posing.advance(0.2);
    let at_two = hash_of(&mut posing);
    posing.advance(0.4);
    let at_six = hash_of(&mut posing);
    check(
        &mut log,
        "pose: a clip plays and its time moves the stage",
        posing.animating() && at_two != 0 && at_six != at_two,
        &format!("wave {at_two:016x} -> {at_six:016x}"),
    );

    // ---- hover cards: placed beside the cursor, inside the window ----
    let mut hover_shell = ui::Shell::new(
        store::net().clone(),
        panel::Panel::new(&args.class, Vec::new(), None, std::array::from_fn(|_| None)),
    );
    hover_shell.panel.open(panel::Target {
        slot: Some(0),
        kind: dfl_types::outfit::Kind::Shader,
    });
    hover_shell
        .panel
        .set_page(shaders.clone(), Some((1, shaders.len() as u64)));
    hover_shell.set_window_size((1600.0, 1000.0));
    let hovered = shaders.first().cloned().expect("a shader");
    let pointer = (500.0f32, 400.0f32);
    let card = (
        tokens::COL_W - 2.0 * tokens::PANEL_PAD,
        tokens::COL_W * 0.82,
    );
    let (card_x, card_y) = ui::Shell::hover_rect(pointer, (1600.0, 1000.0), card);
    let off_cursor = pointer.0 < card_x
        || pointer.0 > card_x + card.0
        || pointer.1 < card_y
        || pointer.1 > card_y + card.1;
    let inside =
        card_x >= 0.0 && card_y >= 0.0 && card_x + card.0 <= 1600.0 && card_y + card.1 <= 1000.0;
    hover_shell.hover_entry_at(hovered.clone(), pointer);
    let pointed = hover_shell.hover_hash() == Some(hovered.hash);
    let escaped = hover_shell.key("escape") && hover_shell.hover_hash().is_none();
    check(
        &mut log,
        "hover: a card beside the cursor, inside the window, escape closes",
        pointed && escaped && off_cursor && inside,
        &format!(
            "{:#x} at {:.0},{:.0} on {:.0}x{:.0}, card {card_x:.0},{card_y:.0}",
            hovered.hash, pointer.0, pointer.1, card.0, card.1
        ),
    );

    // ---- emote art and joint posing ----
    let named = ["wave", "dance", "clap", "thumbs_up", "bow"];
    let figures: Vec<Vec<u8>> = named
        .iter()
        .map(|key| crate::glyph::draw(key).into_raw())
        .collect();
    let inked = |bytes: &[u8]| bytes.chunks(4).filter(|pixel| pixel[3] > 0).count();
    let distinct: std::collections::BTreeSet<&Vec<u8>> = figures.iter().collect();
    check(
        &mut log,
        "pose: named emotes draw distinct figures, not letters",
        distinct.len() == named.len() && figures.iter().all(|figure| inked(figure) > 80),
        &format!(
            "{} figures, ink {:?}",
            distinct.len(),
            figures
                .iter()
                .map(|figure| inked(figure))
                .collect::<Vec<_>>()
        ),
    );
    posing.choose_pose(dfl_types::pose::Preset::Relaxed);
    posing.set_stage_geometry((0.0, 0.0), (300.0, 300.0));
    let joint = dfl_types::pose::JointId::default_choice();
    let other = dfl_types::pose::JointId::from_key("4c").expect("the waist");
    let handle = posing.joint_point(joint);
    let hit = handle.is_some_and(|at| posing.joint_under(at) == Some(joint));
    let angles_before = posing.joint_angles_of(joint);
    let other_before = posing.joint_angles_of(other);
    let yaw_before = posing.camera_yaw().unwrap_or(0.0);
    let image_before = hash_of(&mut posing);
    posing.drag_joint(joint, 20.0, 0.0);
    let angles_after = posing.joint_angles_of(joint);
    let other_after = posing.joint_angles_of(other);
    let image_after = hash_of(&mut posing);
    let yaw_still = posing.camera_yaw().unwrap_or(0.0);
    check(
        &mut log,
        "pose: dragging a joint turns only it and the stage image",
        hit && angles_after != angles_before
            && other_after == other_before
            && image_after != image_before
            && (yaw_still - yaw_before).abs() < f32::EPSILON,
        &format!(
            "{joint:?} at {handle:?}, angles {angles_before:?} -> {angles_after:?}, image {image_before:016x} -> {image_after:016x}"
        ),
    );
    let yaw_before = posing.camera_yaw().unwrap_or(0.0);
    let angles_kept = posing.joint_angles_of(joint);
    posing.drag(5.0, 0.0);
    check(
        &mut log,
        "pose: orbiting away from a handle still moves the camera",
        posing
            .camera_yaw()
            .is_some_and(|yaw| (yaw - yaw_before).abs() > 1e-4)
            && posing.joint_angles_of(joint) == angles_kept,
        &format!("yaw {yaw_before:.4} -> {:?}", posing.camera_yaw()),
    );

    // ---- the Settings panel: opening, a download, clear cache ----
    let real_store = &store::net().store;
    let real_snapshot = catalog::Snapshot::load(real_store.dir());
    let opened_at = std::time::Instant::now();
    let opened = settings::Settings::open(
        real_store,
        real_snapshot.as_ref(),
        settings::Preferences::default(),
    );
    let open_ms = opened_at.elapsed().as_secs_f64() * 1e3;
    check(
        &mut log,
        "settings: opens under 20 ms",
        open_ms < 20.0,
        &format!(
            "{open_ms:.2} ms, {} files / {}, catalog {}",
            opened.store.files,
            settings::bytes(opened.store.bytes),
            opened.catalog.local
        ),
    );
    let snapshot = real_snapshot.clone().unwrap_or_default();
    let walk = settings::Settings::walk(&snapshot, &args.class);
    let listed = settings::entry_count(&snapshot);
    check(
        &mut log,
        "settings: download all walks the class's lists once",
        walk.len() <= listed && (!walk.is_empty() || listed == 0),
        &format!("{} hashes, {listed} entries", walk.len()),
    );

    // A scratch store: two to six real items downloaded, with drags on the
    // stage while the thread runs.
    let scratch = std::path::PathBuf::from("target/native-poc/after13/store");
    let _ = std::fs::remove_dir_all(scratch.parent().unwrap_or(&scratch));
    std::fs::create_dir_all(&scratch)?;
    let scratch_store = store::Store::open(&scratch, false)?;
    let scratch_net = store::Net::new(scratch_store.clone());
    let mut hashes: Vec<u32> = walk.iter().copied().take(6).collect();
    if hashes.len() < 2 {
        hashes = catalog(
            &origin,
            &format!(
                "kind=armor&class={}&slot=helmet&page_size=6&exotic=false",
                args.class
            ),
        )
        .into_iter()
        .map(|entry| entry.hash)
        .collect();
    }
    let mut settings = settings::Settings::open(
        &scratch_store,
        real_snapshot.as_ref(),
        settings::Preferences::default(),
    );
    let mut drag_shell = ui::Shell::new(
        scratch_net.clone(),
        panel::Panel::new(&args.class, Vec::new(), None, std::array::from_fn(|_| None)),
    )
    .with_scene(item::load(
        &args.class,
        args.shader,
        &args.origin,
        &[],
        args.iridescence,
        None,
        false,
        args.game_shaders,
        false,
    )?);
    let chip_at = std::time::Instant::now();
    let chip_ms = drag_shell.open_settings().as_secs_f64() * 1e3;
    let chip = chip_ms < 20.0 && drag_shell.settings().open;
    drag_shell.close_settings();
    check(
        &mut log,
        "settings: the Account chip opens the panel under 20 ms",
        chip,
        &format!("{chip_ms:.2} ms (measured at {chip_at:?})"),
    );
    let drag_size = [320u32, 200u32];
    let _ = drag_shell.stage_image(drag_size);
    drag_shell.take_stage_redraw();
    let started = std::time::Instant::now();
    settings.start_download(scratch_net.clone(), origin.clone(), hashes.clone());
    let mut drag_frames = 0usize;
    let mut progress = settings::Progress::default();
    while started.elapsed().as_secs_f32() < 120.0 {
        settings.poll(&scratch_store);
        progress = settings.progress().unwrap_or_default();
        if !settings.downloading() {
            break;
        }
        if progress.done > 0 {
            drag_shell.drag(3.0, 0.0);
            let _ = drag_shell.stage_image(drag_size);
            drag_frames += 1;
        }
        if progress.done >= 2 && progress.bytes > 0 && drag_frames >= 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let during = progress.clone();
    // Whatever is left is cancelled: the job stops after the item in hand.
    let cancel_at = std::time::Instant::now();
    settings.cancel_download();
    while settings.downloading() && cancel_at.elapsed().as_secs_f32() < 60.0 {
        settings.poll(&scratch_store);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    settings.poll(&scratch_store);
    let (files_now, bytes_now) = scratch_store.usage()?;
    check(
        &mut log,
        "settings: a download progresses, reports bytes and answers drags",
        during.done >= 1 && during.bytes > 0 && files_now > 0 && bytes_now > 0 && drag_frames >= 1,
        &format!(
            "{} / {}, {}, {} files / {}, {drag_frames} drag frames, {:?}",
            during.done,
            during.queued,
            settings::bytes(during.bytes),
            files_now,
            settings::bytes(bytes_now),
            during.error
        ),
    );
    check(
        &mut log,
        "settings: cancel stops the job",
        !settings.downloading(),
        &format!("{:?}", settings.progress().map(|p| p.phase)),
    );
    // Clear cache: the files go, catalog.json and settings.json stay.
    let preferences = settings::Preferences { auto_check: false };
    preferences.save(&scratch)?;
    let _ = catalog::refresh(&origin, &args.class, &scratch, false)?;
    let catalog_bytes = std::fs::metadata(scratch.join("catalog.json"))
        .map(|meta| meta.len())
        .unwrap_or(0);
    let mut settings = settings::Settings::open(
        &scratch_store,
        catalog::Snapshot::load(&scratch).as_ref(),
        preferences.clone(),
    );
    settings.clear_cache(&scratch_store);
    let (left_files, _) = scratch_store.usage()?;
    check(
        &mut log,
        "settings: clear cache keeps catalog.json and settings.json",
        left_files == 0
            && catalog_bytes > 0
            && scratch.join("catalog.json").exists()
            && scratch.join("settings.json").exists(),
        &format!("{left_files} files left, catalog {catalog_bytes} B"),
    );
    // The picker after the clear: offline, from the snapshot, no request.
    let offline_store = store::Store::open(&scratch, true)?;
    let offline_net = store::Net::new(offline_store.clone());
    let _ = &offline_net;
    store::net().reset_attempts();
    let refresh = catalog::refresh(&origin, &args.class, &scratch, true)?;
    let offline_snapshot = catalog::Snapshot::load(&scratch);
    let entries = offline_snapshot
        .as_ref()
        .and_then(|snapshot| {
            snapshot.entries_for(
                panel::Target {
                    slot: Some(0),
                    kind: dfl_types::outfit::Kind::Armor,
                },
                &args.class,
            )
        })
        .map_or(0, |entries| entries.len());
    let attempts = store::net()
        .attempts
        .load(std::sync::atomic::Ordering::Relaxed);
    check(
        &mut log,
        "settings: after the clear the picker works offline, 0 requests",
        attempts == 0 && entries > 0 && refresh.offline,
        &format!("{entries} helmet entries, {attempts} requests"),
    );
    let reopened = settings::Settings::open(
        &offline_store,
        offline_snapshot.as_ref(),
        settings::Preferences::default(),
    );
    check(
        &mut log,
        "settings: the About and Local data lines are filled",
        reopened.catalog.offline
            && !reopened.store.path.is_empty()
            && reopened.store.files == 0
            && !settings::target().is_empty(),
        &format!(
            "offline {}, store {}, target {}",
            reopened.catalog.offline,
            reopened.store.path,
            settings::target()
        ),
    );

    let mut text = format!("panel selftest: {pass} passed, {fail} failed, no window opened\n");
    text.push_str(&log.join("\n"));
    text.push('\n');
    std::fs::write(format!("{dir}/selftest.log"), &text)?;
    std::fs::write(
        format!("{dir}/bounds.tsv"),
        format!(
            "width\telement\tleft\tright\twidth\n{}\n",
            bounds.join("\n")
        ),
    )?;
    eprintln!("panel selftest: {pass} passed, {fail} failed -> {dir}/selftest.log");
    Ok(())
}
