#[cfg(feature = "hydrate")]
use super::browser;
use dfl_types::pose::JointId;
use leptos::{ev, prelude::*};
use state::outfit::Editor;

pub(super) fn joint_down(event: &ev::PointerEvent, joint: JointId, editor: Editor) {
    editor.joint.set(joint);
    #[cfg(feature = "hydrate")]
    browser::joint_down(event, joint, editor);
    #[cfg(not(feature = "hydrate"))]
    let _ = event;
}

pub(super) fn pointer_down(event: &ev::PointerEvent) {
    #[cfg(feature = "hydrate")]
    browser::pointer_down(event);
    #[cfg(not(feature = "hydrate"))]
    let _ = event;
}

pub(super) fn pointer_move(event: &ev::PointerEvent) {
    #[cfg(feature = "hydrate")]
    browser::pointer_move(event);
    #[cfg(not(feature = "hydrate"))]
    let _ = event;
}

pub(super) fn pointer_up(event: &ev::PointerEvent) {
    #[cfg(feature = "hydrate")]
    browser::pointer_up(event);
    #[cfg(not(feature = "hydrate"))]
    let _ = event;
}

pub(super) fn wheel(event: &ev::WheelEvent) {
    #[cfg(feature = "hydrate")]
    browser::wheel(event);
    #[cfg(not(feature = "hydrate"))]
    let _ = event;
}
