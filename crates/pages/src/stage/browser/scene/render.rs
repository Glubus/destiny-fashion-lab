use crate::stage::browser::pose::{marker_positions, update_rig};
use crate::stage::browser::state::{PLAYBACK, with_state};
use leptos::prelude::*;

/// Schedules a frame.
pub fn redraw() {
    let mut schedule = false;
    with_state(|state| {
        if !state.frame_pending {
            state.frame_pending = true;
            schedule = true;
        }
    });
    if schedule {
        request_animation_frame(draw);
    }
}

fn draw() {
    let now = js_sys::Date::now();
    let moving = PLAYBACK.with_borrow_mut(|playback| {
        playback.settle(now);
        playback.running()
    });
    if moving {
        update_rig();
    }
    let mut shown = None;
    let mut failed = None;
    let mut mounted = false;
    // The view keeps sliding for a moment, and only then rests.
    let mut sliding = false;
    // A part that moves by itself keeps frames coming too.
    let mut alive = false;
    with_state(|state| {
        state.frame_pending = false;
        mounted = state.canvas.is_connected();
        sliding = state.slide.follow(now);
        state.scene.set_view_shift(state.slide.current);
        let ratio = state.quality.pixel_ratio(window().device_pixel_ratio());
        let width = (f64::from(state.canvas.client_width()) * ratio).round() as u32;
        let height = (f64::from(state.canvas.client_height()) * ratio).round() as u32;
        if width == 0 || height == 0 {
            return;
        }
        if state.canvas.width() != width || state.canvas.height() != height {
            state.canvas.set_width(width);
            state.canvas.set_height(height);
        }
        state
            .scene
            .set_time((js_sys::Date::now() / 1000.0 % 3600.0) as f32);
        state.scene.render_to_canvas(width, height);
        alive = state.scene.animated();
        shown = Some((state.markers, marker_positions(&state.scene)));
        // The parts it could not build are missing from the frame.
        failed = viewer::take_shader_error().map(|error| (state.status, error));
    });
    if let Some((status, error)) = failed {
        status.update(|s| s.error = Some(format!("drawing: {error}")));
    }
    if let Some((markers, positions)) = shown
        && markers.with_untracked(|m| *m != positions)
    {
        markers.set(positions);
    }
    // Frames keep coming while something moves, and only then.
    if (moving || alive || sliding) && mounted {
        redraw();
    }
}
