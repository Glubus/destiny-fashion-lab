//! The Settings panel: opening, a download beside stage drags, clear cache
//! and the offline picker.

use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;

use super::{Checks, Ctx};
use crate::{catalog, panel, settings, store};

/// A throwaway store the download and clear-cache checks fill.
struct Scratch {
    dir: PathBuf,
    store: Arc<store::Store>,
    net: Arc<store::Net>,
}

impl Scratch {
    fn new() -> Result<Self, Box<dyn Error>> {
        let dir = PathBuf::from("target/native-poc/after13/store");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap_or(&dir));
        std::fs::create_dir_all(&dir)?;
        let store = store::Store::open(&dir, false)?;
        let net = store::Net::new(store.clone());
        Ok(Self { dir, store, net })
    }
}

pub fn run(cx: &Ctx, checks: &mut Checks) -> Result<(), Box<dyn Error>> {
    let real_store = &store::net().store;
    let real_snapshot = catalog::Snapshot::load(real_store.dir());
    opens_fast(real_store, real_snapshot.as_ref(), checks);
    let walk = download_walk(cx, real_snapshot.as_ref(), checks);
    let scratch = Scratch::new()?;
    download(cx, &scratch, real_snapshot.as_ref(), &walk, checks)?;
    clear_cache(cx, &scratch, checks)?;
    offline(cx, &scratch, checks)
}

fn opens_fast(real_store: &store::Store, snapshot: Option<&catalog::Snapshot>, checks: &mut Checks) {
    let opened_at = std::time::Instant::now();
    let opened = settings::Settings::open(real_store, snapshot, settings::Preferences::default());
    let open_ms = opened_at.elapsed().as_secs_f64() * 1e3;
    checks.check(
        "settings: opens under 20 ms",
        open_ms < 20.0,
        &format!(
            "{open_ms:.2} ms, {} files / {}, catalog {}",
            opened.store.files,
            settings::bytes(opened.store.bytes),
            opened.catalog.local
        ),
    );
}

/// The hashes "Download all" would walk for the class.
fn download_walk(cx: &Ctx, snapshot: Option<&catalog::Snapshot>, checks: &mut Checks) -> Vec<u32> {
    let snapshot = snapshot.cloned().unwrap_or_default();
    let walk = settings::Settings::walk(&snapshot, &cx.args.class);
    let listed = settings::entry_count(&snapshot);
    checks.check(
        "settings: download all walks the class's lists once",
        walk.len() <= listed && (!walk.is_empty() || listed == 0),
        &format!("{} hashes, {listed} entries", walk.len()),
    );
    walk
}

/// Two to six real items downloaded into the scratch store, with drags on
/// the stage while the thread runs, then cancelled.
fn download(
    cx: &Ctx,
    scratch: &Scratch,
    snapshot: Option<&catalog::Snapshot>,
    walk: &[u32],
    checks: &mut Checks,
) -> Result<(), Box<dyn Error>> {
    let mut hashes: Vec<u32> = walk.iter().copied().take(6).collect();
    if hashes.len() < 2 {
        hashes = panel::fetch(
            &cx.origin,
            &format!(
                "kind=armor&class={}&slot=helmet&page_size=6&exotic=false",
                cx.args.class
            ),
        )
        .into_iter()
        .map(|entry| entry.hash)
        .collect();
    }
    let mut settings =
        settings::Settings::open(&scratch.store, snapshot, settings::Preferences::default());
    let mut drag_shell = cx
        .bare_shell_on(scratch.net.clone())
        .with_scene(cx.load(&[], false)?);
    let chip_at = std::time::Instant::now();
    let chip_ms = drag_shell.open_settings().as_secs_f64() * 1e3;
    let chip = chip_ms < 20.0 && drag_shell.settings().open;
    drag_shell.close_settings();
    checks.check(
        "settings: the Account chip opens the panel under 20 ms",
        chip,
        &format!("{chip_ms:.2} ms (measured at {chip_at:?})"),
    );
    let drag_size = [320u32, 200u32];
    let _ = drag_shell.stage_image(drag_size);
    drag_shell.take_stage_redraw();
    let started = std::time::Instant::now();
    settings.start_download(scratch.net.clone(), cx.origin.clone(), hashes);
    let mut drag_frames = 0usize;
    let mut progress = settings::Progress::default();
    while started.elapsed().as_secs_f32() < 120.0 {
        settings.poll(&scratch.store);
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
        settings.poll(&scratch.store);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    settings.poll(&scratch.store);
    let (files_now, bytes_now) = scratch.store.usage()?;
    checks.check(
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
    checks.check(
        "settings: cancel stops the job",
        !settings.downloading(),
        &format!("{:?}", settings.progress().map(|p| p.phase)),
    );
    Ok(())
}

/// Clear cache: the files go, catalog.json and settings.json stay.
fn clear_cache(cx: &Ctx, scratch: &Scratch, checks: &mut Checks) -> Result<(), Box<dyn Error>> {
    let preferences = settings::Preferences { auto_check: false };
    preferences.save(&scratch.dir)?;
    let _ = catalog::refresh(&cx.origin, &cx.args.class, &scratch.dir, false)?;
    let catalog_bytes = std::fs::metadata(scratch.dir.join("catalog.json"))
        .map(|meta| meta.len())
        .unwrap_or(0);
    let mut settings = settings::Settings::open(
        &scratch.store,
        catalog::Snapshot::load(&scratch.dir).as_ref(),
        preferences,
    );
    settings.clear_cache(&scratch.store);
    let (left_files, _) = scratch.store.usage()?;
    checks.check(
        "settings: clear cache keeps catalog.json and settings.json",
        left_files == 0
            && catalog_bytes > 0
            && scratch.dir.join("catalog.json").exists()
            && scratch.dir.join("settings.json").exists(),
        &format!("{left_files} files left, catalog {catalog_bytes} B"),
    );
    Ok(())
}

/// The picker after the clear: offline, from the snapshot, no request; and
/// the About and Local data lines.
fn offline(cx: &Ctx, scratch: &Scratch, checks: &mut Checks) -> Result<(), Box<dyn Error>> {
    let offline_store = store::Store::open(&scratch.dir, true)?;
    let offline_net = store::Net::new(offline_store.clone());
    let _ = &offline_net;
    store::net().reset_attempts();
    let refresh = catalog::refresh(&cx.origin, &cx.args.class, &scratch.dir, true)?;
    let offline_snapshot = catalog::Snapshot::load(&scratch.dir);
    let entries = offline_snapshot
        .as_ref()
        .and_then(|snapshot| {
            snapshot.entries_for(
                panel::Target {
                    slot: Some(0),
                    kind: dfl_types::outfit::Kind::Armor,
                },
                &cx.args.class,
            )
        })
        .map_or(0, |entries| entries.len());
    let attempts = store::net()
        .attempts
        .load(std::sync::atomic::Ordering::Relaxed);
    checks.check(
        "settings: after the clear the picker works offline, 0 requests",
        attempts == 0 && entries > 0 && refresh.offline,
        &format!("{entries} helmet entries, {attempts} requests"),
    );
    let reopened = settings::Settings::open(
        &offline_store,
        offline_snapshot.as_ref(),
        settings::Preferences::default(),
    );
    checks.check(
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
    Ok(())
}
