//! Equipping an item and reloading the stage: the first load, the clicks,
//! the wired image swap, the async load and the scene cache.

use std::error::Error;

use super::{Checks, Ctx, DIR, file_hash, image_hash};
use crate::{gpu, item, math, panel, ui};

/// What the equip check leaves for the later ones: the helmet it picked and
/// the stage before and after the swap.
pub struct Equip {
    pub pick: panel::Entry,
    pub before_scene: item::Scene,
    pub after_scene: item::Scene,
    pub camera: math::Camera,
}

/// The first helmet that is not the current one, equipped and reloaded.
pub fn equip(cx: &mut Ctx, checks: &mut Checks) -> Result<Equip, Box<dyn Error>> {
    cx.board.open_slot(0, cx.slots[0].clone());
    // The default load already wears the catalog's first helmet; equip the
    // next one so the reload has something to change.
    // A helmet of another model: the AION ornaments share the base item's
    // mesh and the shader's dyes, so they would render the same frame.
    let default_helmet = cx.slots[0][0].hash;
    let pick = cx.slots[0]
        .iter()
        .find(|entry| entry.hash != default_helmet && !entry.name.starts_with("AION"))
        .cloned()
        .unwrap_or_else(|| cx.slots[0][0].clone());
    let outfit = cx
        .board
        .equip(0, pick.hash)
        .ok_or("the helmet list did not take")?;
    let before_scene = cx.load(&[], false)?;
    let camera = math::Camera::framing(before_scene.min, before_scene.max);
    let before_png = format!("{DIR}/before.png");
    let after_png = format!("{DIR}/after.png");
    snapshot(cx, &before_scene, &camera, &before_png)?;
    let started = std::time::Instant::now();
    let after_scene = cx.load(&outfit.items, false)?;
    let reload = started.elapsed();
    snapshot(cx, &after_scene, &camera, &after_png)?;
    let (old, new) = (file_hash(&before_png), file_hash(&after_png));
    checks.check(
        "equip: the helmet changed and the frame with it",
        pick.hash != 0 && old != new,
        &format!(
            "helmet {:#x} (\"{}\"), frame {old:016x} -> {new:016x}, reload {:.2} s",
            pick.hash,
            pick.name,
            reload.as_secs_f32()
        ),
    );
    Ok(Equip {
        pick,
        before_scene,
        after_scene,
        camera,
    })
}

/// A 400x500 frame at the start, to `path`.
fn snapshot(
    cx: &Ctx,
    scene: &item::Scene,
    camera: &math::Camera,
    path: &str,
) -> Result<(), Box<dyn Error>> {
    gpu::snapshot(
        scene,
        camera,
        400,
        500,
        0.0,
        cx.args.studio,
        cx.args.self_shadow,
        cx.args.ssao,
        path,
    )
}

/// The same equip through the shell's click, counted.
pub fn click_equip(cx: &Ctx, equip: &Equip, checks: &mut Checks) {
    let pick = &equip.pick;
    let mut clicks = cx.catalog_shell();
    clicks.click_slot(0);
    clicks.set_entries(0, cx.slots[0].clone());
    let entry_index = cx.helmet_index(pick);
    let clicked = clicks.click_entry(entry_index) && clicks.reloads() == 1;
    checks.check(
        "click: the ornament row equips and asks one reload",
        clicked,
        &format!(
            "entry {entry_index} (\"{}\"), reloads {}",
            pick.name,
            clicks.reloads()
        ),
    );
}

pub fn click_random(cx: &Ctx, checks: &mut Checks) {
    let mut random_clicks = cx.catalog_shell();
    let random_ok = random_clicks.click_random(cx.slots.clone(), 11) && random_clicks.reloads() == 1;
    let filled = random_clicks
        .panel
        .slots
        .iter()
        .filter(|slot| slot.is_some())
        .count();
    checks.check(
        "click: Random look fills five slots with one reload",
        random_ok && filled == 5,
        &format!("{filled} slots, reloads {}", random_clicks.reloads()),
    );
}

/// The wired path: a click on an entry row reloads the stage, and the image
/// the stage element draws changes with it.
pub fn wired(cx: &Ctx, equip: &Equip, checks: &mut Checks) -> Result<(), Box<dyn Error>> {
    let pick = &equip.pick;
    let mut wired = cx.catalog_shell().with_scene(cx.load(&[], false)?);
    let size = [320u32, 200u32];
    let image_before = wired.stage_image(size).map(|image| image_hash(&image));
    wired.click_slot(0);
    wired.set_entries(0, cx.slots[0].clone());
    wired.click_entry(cx.helmet_index(pick));
    let status = wired.start_reload();
    let image_after = wired.stage_image(size).map(|image| image_hash(&image));
    checks.check(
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
    Ok(())
}

/// The click no longer waits for the load: `begin_reload` returns at once,
/// the thread runs, and the poll installs it.
pub fn in_flight(cx: &Ctx, equip: &Equip, checks: &mut Checks) -> Result<(), Box<dyn Error>> {
    let mut async_shell = cx.catalog_shell().with_scene(cx.load(&[], false)?);
    async_shell.click_slot(0);
    async_shell.set_entries(0, cx.slots[0].clone());
    async_shell.click_entry(cx.helmet_index(&equip.pick));
    let click_blocked = std::time::Instant::now();
    let started = async_shell.begin_reload();
    let click_ms = click_blocked.elapsed().as_secs_f64() * 1e3;
    // A click while one is in flight does not start a second load: it stays
    // owed and starts when the first lands.
    async_shell.click_random(cx.slots.clone(), 3);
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
    checks.check(
        "reload: the click returns at once, the load finishes later",
        started.is_some() && queued && click_ms < 50.0 && installed.is_some(),
        &format!("click {click_ms:.3} ms, loads {total_s:.1} s, {installed:?}"),
    );
    checks.check(
        "reload: a click during a load runs once that load lands",
        !async_shell.is_loading()
            && async_shell.take_reload().is_none()
            && installed
                .as_deref()
                .is_some_and(|status| status != "loading…"),
        "nothing owed, nothing loading, the last outfit landed",
    );
    Ok(())
}

/// Polls `shell` until a reload lands or a minute passes.
fn wait_installed(shell: &mut ui::Shell) -> Option<String> {
    let started = std::time::Instant::now();
    let mut installed = None;
    while installed.is_none() && started.elapsed().as_secs_f32() < 60.0 {
        installed = shell.poll_reload();
        if installed.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    }
    installed
}

/// A first load goes to the network, the same outfit again installs from
/// memory, and coming back to it later still hits.
pub fn cache(cx: &Ctx, checks: &mut Checks) {
    let mut cached_shell = cx.catalog_shell();
    let miss_started = std::time::Instant::now();
    cached_shell.click_class(1);
    cached_shell.begin_reload();
    wait_installed(&mut cached_shell);
    let miss_ms = miss_started.elapsed().as_secs_f64() * 1e3;
    let image_first = cached_shell
        .stage_image([320, 200])
        .map(|image| image_hash(&image));
    // The same outfit again: a cache hit. The hit now puts the scene on the stage's device (its textures), which the miss also pays.
    let hit_started = std::time::Instant::now();
    let status = cached_shell.reload_current();
    let hit_ms = hit_started.elapsed().as_secs_f64() * 1e3;
    let image_second = cached_shell
        .stage_image([320, 200])
        .map(|image| image_hash(&image));
    checks.check(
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
        wait_installed(&mut cached_shell);
    }
    cached_shell.click_class(1);
    let back = cached_shell.begin_reload();
    let (hits, misses, kept) = cached_shell.cache_stats();
    checks.check(
        "cache: after another outfit and back, still a hit",
        back.as_deref()
            .is_some_and(|text| text.starts_with("cached"))
            && kept == 2,
        &format!("{back:?}, {hits} hits, {misses} misses, {kept}/8 kept"),
    );
}
