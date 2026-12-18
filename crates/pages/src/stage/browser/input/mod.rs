pub(in crate::stage::browser) mod joint_drag;

use self::joint_drag::{drag_joint, screen_point};
use crate::stage::browser::scene::render::redraw;
use crate::stage::browser::state::{JOINT_DRAG, with_state};
use crate::stage::touch::Gesture;
use leptos::ev;

/// Zoom factor per pixel of wheel scroll.
const ZOOM_PER_PIXEL: f64 = 0.001;

/// Where `event` is, in client pixels.
fn client_point(event: &ev::PointerEvent) -> [f64; 2] {
    [f64::from(event.client_x()), f64::from(event.client_y())]
}

/// The pointer that is moving a joint, if one is.
fn joint_pointer() -> Option<i32> {
    JOINT_DRAG.with_borrow(|drag| drag.as_ref().map(|drag| drag.pointer))
}

pub fn pointer_down(event: &ev::PointerEvent) {
    // A finger on a joint owns the gesture: another one does not
    // start a pinch.
    if joint_pointer().is_some() {
        return;
    }
    with_state(|state| {
        state
            .pointers
            .press(event.pointer_id(), client_point(event));
        let _ = state.canvas.set_pointer_capture(event.pointer_id());
    });
}

pub fn pointer_move(event: &ev::PointerEvent) {
    match joint_pointer() {
        Some(pointer) if pointer == event.pointer_id() => drag_joint(event),
        Some(_) => {}
        None => move_camera(event),
    }
}

/// Turns or zooms the camera as the pointers on the canvas say.
fn move_camera(event: &ev::PointerEvent) {
    let mut moved = false;
    with_state(|state| {
        let Some(gesture) = state
            .pointers
            .moved(event.pointer_id(), client_point(event))
        else {
            return;
        };
        match gesture {
            Gesture::Orbit([dx, dy]) => state.scene.orbit(dx, dy),
            Gesture::Pinch(factor) => state.scene.zoom(factor),
        }
        moved = true;
    });
    if moved {
        redraw();
    }
}

pub fn pointer_up(event: &ev::PointerEvent) {
    let id = event.pointer_id();
    if joint_pointer() == Some(id) {
        JOINT_DRAG.set(None);
    }
    with_state(|state| {
        state.pointers.release(id);
        let _ = state.canvas.release_pointer_capture(id);
    });
}

/// Zooms about the point under the cursor.
pub fn wheel(event: &ev::WheelEvent) {
    let factor = (event.delta_y() * ZOOM_PER_PIXEL).exp() as f32;
    let screen = screen_point(event);
    with_state(|state| match screen {
        Some(screen) => state.scene.zoom_at(factor, screen),
        None => state.scene.zoom(factor),
    });
    redraw();
}
