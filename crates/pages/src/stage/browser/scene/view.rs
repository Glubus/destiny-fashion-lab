//! The view sliding beside the open picker: the projection moves and
//! shrinks the guardian into the part of the stage the flyout leaves free,
//! without touching the camera the user set.

use crate::stage::browser::scene::render::redraw;
use crate::stage::browser::state::{STATE, State};
use crate::stage::overlay::free_rect;
use leptos::prelude::*;
use viewer::ViewShift;

/// How long the view takes to slide to a new framing, in milliseconds.
const SLIDE_MS: f64 = 200.0;

/// The stage's view, sliding between framings with an ease.
#[derive(Debug, Clone, Copy)]
pub(in crate::stage::browser) struct ViewSlide {
    from: ViewShift,
    to: ViewShift,
    /// `Date.now()` when the slide started.
    start: f64,
    /// The shift on screen now.
    pub(in crate::stage::browser) current: ViewShift,
}

impl ViewSlide {
    /// The camera's own framing, at rest.
    pub(in crate::stage::browser) fn rest() -> Self {
        Self {
            from: ViewShift::NONE,
            to: ViewShift::NONE,
            start: 0.0,
            current: ViewShift::NONE,
        }
    }

    /// Heads for `to` from wherever the view is now; false when it is
    /// already headed there.
    pub(in crate::stage::browser) fn aim(&mut self, to: ViewShift, now: f64) -> bool {
        if to == self.to {
            return false;
        }
        self.from = self.current;
        self.to = to;
        self.start = now;
        true
    }

    /// Follows the slide to `now`; true while it is still moving.
    pub(in crate::stage::browser) fn follow(&mut self, now: f64) -> bool {
        if self.current == self.to && self.from == self.to {
            return false;
        }
        let progress = ((now - self.start) / SLIDE_MS).clamp(0.0, 1.0) as f32;
        // Smooth in and out, like the CSS `ease`.
        let eased = progress * progress * (3.0 - 2.0 * progress);
        self.current = self.from.lerp(self.to, eased);
        progress < 1.0
    }
}

/// Schedules the view to fit beside the picker, once the browser has laid
/// its flyout out and the canvas has caught up with a size change.
pub(crate) fn refit() {
    request_animation_frame(measure);
}

fn measure() {
    let mut aimed = false;
    STATE.with_borrow_mut(|state| {
        let Some(state) = state else {
            return;
        };
        let to = shift_for(state);
        aimed = state.slide.aim(to, js_sys::Date::now());
    });
    if aimed {
        redraw();
    }
}

/// The shift that puts the loaded guardian in the part of the stage the
/// open picker leaves free; the camera's own framing without a flyout.
fn shift_for(state: &mut State) -> ViewShift {
    let canvas = state.canvas.get_bounding_client_rect();
    let (width, height) = (canvas.width(), canvas.height());
    if width <= 0.0 || height <= 0.0 {
        return ViewShift::NONE;
    }
    let Some(flyout) = flyout_rect(state) else {
        return ViewShift::NONE;
    };
    let inset = top_inset(state, &canvas);
    let left = ((flyout.left() - canvas.left()) / width).clamp(0.0, 1.0) as f32;
    let right = ((flyout.right() - canvas.left()) / width).clamp(0.0, 1.0) as f32;
    let top = ((flyout.top() - canvas.top()) / height).clamp(0.0, 1.0) as f32;
    let bottom = ((flyout.bottom() - canvas.top()) / height).clamp(0.0, 1.0) as f32;
    let Some(free) = free_rect([left, top, right, bottom], inset) else {
        return ViewShift::NONE;
    };
    let Some(content) = state.scene.content_frame() else {
        return ViewShift::NONE;
    };
    ViewShift::framing(content, free)
}

/// The stage the canvas draws on.
fn stage_of(state: &State) -> Option<web_sys::Element> {
    state.canvas.closest(".gu-editor-stage").ok().flatten()
}

/// The picker's flyout, while one is open over this stage.
fn flyout_rect(state: &State) -> Option<web_sys::DomRect> {
    let flyout = stage_of(state)?
        .query_selector(".gu-flyout")
        .ok()
        .flatten()?;
    Some(flyout.get_bounding_client_rect())
}

/// How much of the canvas top the floating bar over the stage takes, as a
/// fraction, with a little air; 0 when there is no bar.
fn top_inset(state: &State, canvas: &web_sys::DomRect) -> f32 {
    const AIR: f64 = 8.0;
    let height = canvas.height();
    if height <= 0.0 {
        return 0.0;
    }
    let Some(bar) =
        stage_of(state).and_then(|stage| stage.query_selector(".gu-floatbar").ok().flatten())
    else {
        return 0.0;
    };
    let bar = bar.get_bounding_client_rect();
    (((bar.bottom() - canvas.top() + AIR) / height).clamp(0.0, 1.0)) as f32
}
