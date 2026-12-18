//! The stage the bridge hands GPUI: its size, its pixels, its determinism,
//! and when it redraws.

use std::collections::HashSet;
use std::error::Error;

use super::reload::Equip;
use super::{Checks, Ctx, DIR, fnv};
use crate::{gpu, panel};

/// The stage the bridge would hand GPUI: rendered at the stage rect, read
/// back, and BGRA-ordered, with real content.
pub fn bgra(cx: &Ctx, equip: &Equip, checks: &mut Checks) -> Result<(), Box<dyn Error>> {
    let wide = panel::layout(1600.0, 1000.0, [false; 2]);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let stage_width = wide.stage.width().max(1.0) as u32;
    let stage_height = 1000;
    let path = format!("{DIR}/stage.png");
    gpu::snapshot(
        &equip.before_scene,
        &equip.camera,
        stage_width,
        stage_height,
        0.0,
        cx.args.studio,
        cx.args.self_shadow,
        cx.args.ssao,
        &path,
    )?;
    let stage_png = image::open(&path)?.to_rgba8();
    let pixels: Vec<[u8; 4]> = stage_png
        .pixels()
        .map(|pixel| [pixel[2], pixel[1], pixel[0], 255])
        .collect();
    let distinct = {
        let mut seen = HashSet::new();
        for pixel in pixels.iter().step_by(97) {
            seen.insert(*pixel);
        }
        seen.len()
    };
    let size_ok = stage_png.width() == stage_width && stage_png.height() == stage_height;
    checks.check(
        "stage: BGRA of the stage rect has content",
        size_ok && distinct > 64,
        &format!(
            "{stage_width}x{stage_height}, {} KiB, {distinct} distinct sampled colours",
            pixels.len() / 1024
        ),
    );
    Ok(())
}

/// Two renders of the same scene at the same size are byte-identical
/// (determinism), and the image the element draws is that size and not a
/// flat colour.
pub fn deterministic(
    cx: &Ctx,
    equip: &Equip,
    checks: &mut Checks,
) -> Result<(), Box<dyn Error>> {
    let stage_size = [640u32, 320u32];
    let bgra = [
        gpu::stage_bytes(&equip.after_scene, &equip.camera, stage_size)?,
        gpu::stage_bytes(&equip.after_scene, &equip.camera, stage_size)?,
    ];
    let (first_hash, second_hash) = (
        fnv(bgra[0].iter().copied()),
        fnv(bgra[1].iter().copied()),
    );
    let mut shell = cx.bare_shell().with_scene(cx.load(&[], false)?);
    let image = shell.stage_image(stage_size);
    let (element_size, element_distinct) = image
        .as_ref()
        .and_then(|image| image.as_bytes(0))
        .map_or((0, 0), |bytes| {
            let mut seen = HashSet::new();
            for pixel in bytes.as_chunks::<4>().0.iter().step_by(97) {
                seen.insert([pixel[0], pixel[1], pixel[2]]);
            }
            (bytes.len() / 4, seen.len())
        });
    checks.check(
        "stage: two renders of one scene are identical, the image is not flat",
        first_hash == second_hash
            && element_size == (stage_size[0] * stage_size[1]) as usize
            && element_distinct > 64,
        &format!(
            "offscreen {first_hash:016x} == {second_hash:016x}, image {element_size} px, {element_distinct} sampled colours"
        ),
    );
    Ok(())
}

/// The shell's redraw counter: one stage render per change, none idle.
pub fn redraw(cx: &Ctx, checks: &mut Checks) {
    let mut shell = cx.bare_shell();
    let first = shell.take_stage_redraw();
    let idle_a = shell.take_stage_redraw();
    let idle_b = shell.take_stage_redraw();
    checks.check(
        "stage: one redraw on change, zero while idle",
        first && !idle_a && !idle_b && shell.redraws() == 1,
        &format!("redraws {}", shell.redraws()),
    );
}

/// The drag's half-resolution frame and the release's refine.
pub fn drag_refine(cx: &Ctx, equip: &Equip, checks: &mut Checks) {
    let mut drag_probe = cx.bare_shell().with_scene(equip.before_scene.clone());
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
    checks.check(
        "perf: a drag renders at half size, the release refines at full",
        half == [160, 100] && full == probe_size,
        &format!("drag {half:?}, release {full:?}"),
    );
}
