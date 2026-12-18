//! `--ui-perf`: the stage's frame cost, measured.

use std::error::Error;

use crate::{item, panel, store, ui};

/// A cheap checksum of the frame: every 31st byte, summed.
fn sample_sum(image: &gpui::RenderImage) -> u64 {
    image.as_bytes(0).map_or(0, |bytes| {
        bytes.iter().step_by(31).map(|b| u64::from(*b)).sum()
    })
}

/// The stage's frame cost, measured: a drag renders at half resolution, the
/// release refines at full, and the click reload's image is timed from the
/// press. No window; the same GPU path the shell uses.
pub fn run(scene: &item::Scene) -> Result<(), Box<dyn Error>> {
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
            let before = shell.stage_image(size).map(|image| sample_sum(&image));
            let started = std::time::Instant::now();
            if shell.click_entry(1) && shell.begin_reload().is_some() {
                while started.elapsed().as_secs_f32() < 60.0 {
                    if shell.poll_reload().is_some() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                let after = shell.stage_image(size).map(|image| sample_sum(&image));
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
