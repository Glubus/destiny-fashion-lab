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
mod cli;
mod export;
mod game;
mod glyph;
mod gpu;
mod item;
mod log;
mod math;
mod panel;
mod perf;
mod probe;
mod selftest;
mod settings;
mod shell;
mod ssao;
mod store;
mod studio;
mod ui;

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;

use cli::Args;

/// The class's catalog snapshot refreshed, and the version gate's line.
fn refresh_catalog(args: &Args, dir: &Path) -> Result<(), Box<dyn Error>> {
    let refresh = catalog::refresh(&args.origin, &args.class, dir, args.offline)?;
    println!("{}", catalog::report(&refresh));
    println!(
        "snapshot: {} bytes, {} network requests",
        catalog::Snapshot::bytes(dir),
        store::net()
            .attempts
            .load(std::sync::atomic::Ordering::Relaxed)
    );
    Ok(())
}

/// What the local store holds, by category.
fn store_stats() -> Result<(), Box<dyn Error>> {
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
    Ok(())
}

/// A glTF mesh per batch, read back to prove the file.
fn export_glb(scene: &item::Scene, time: f32, path: &str) -> Result<(), Box<dyn Error>> {
    let written = export::write_glb(scene, time, path)?;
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
    Ok(())
}

/// `--ui` is the only path that opens a window: hidden and inactive unless
/// `--windowed` asked for it.
fn run_ui(args: &Args, scene: item::Scene, dir: &Path) -> Result<(), Box<dyn Error>> {
    // The panel starts with what the scene wears, icons included, so the
    // tiles are never empty.
    let mut panel = panel::Panel::new(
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
    if settings::Preferences::load(dir).auto_check {
        let refresh = catalog::refresh(&args.origin, &args.class, dir, args.offline)?;
        eprintln!("{}", catalog::report(&refresh));
    }
    let snapshot = catalog::Snapshot::load(dir).map(std::sync::Arc::new);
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
    ui::run(
        scene,
        panel,
        store::net().clone(),
        snapshot,
        args.windowed,
        args.ui_size,
        start,
    )
}

/// The camera and frame size the debug probes render at.
fn debug_view(args: &Args, scene: &item::Scene) -> (math::Camera, u32, u32) {
    let camera = math::Camera::framing(scene.min, scene.max);
    let (width, height) = args
        .snapshot
        .as_ref()
        .map_or((900, 1100), |(_, w, h)| (*w, *h));
    (camera, width, height)
}

fn run() -> Result<(), Box<dyn Error>> {
    let args = cli::parse_args();
    let dir = args
        .data_dir
        .as_deref()
        .map_or_else(store::default_dir, std::path::PathBuf::from);
    let store = store::Store::open(&dir, args.offline)?;
    let net = store::Net::new(store);
    store::init(net);
    if args.refresh_catalog {
        return refresh_catalog(&args, &dir);
    }
    if args.store_stats {
        return store_stats();
    }
    log::set_verbose(
        args.verbose || args.debug_batches.is_some() || args.debug_ids.is_some() || args.effects,
    );
    // The shell shows the guardian's weapon as the web does: the default
    // rifle when the command line names none. The rig loads with it, so the
    // weapon hangs on the grip bone instead of the origin.
    let want_weapon = args.weapon.or_else(|| args.ui.then(item::default_weapon));
    let mut scene = item::load(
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
        return export_glb(&scene, args.time, path);
    }
    if args.ui_perf {
        return perf::run(&scene);
    }
    if args.ui {
        return run_ui(&args, scene, &dir);
    }
    if args.ui_selftest {
        return selftest::run(&args);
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
        return probe::gpui_window();
    }
    if let Some((input, output)) = cli::glsl_probe_paths() {
        return probe::glsl(&input, &output);
    }
    if let Some(dir) = &args.debug_ids {
        let (camera, width, height) = debug_view(&args, &scene);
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
        let (camera, width, height) = debug_view(&args, &scene);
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
