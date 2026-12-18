use crate::stage::browser::state::{JOINT_DRAG, JointDrag, RIGGING, STATE, Turn, with_state};
use dfl_types::pose::{Drag, JointId, JointTip};
use leptos::{ev, prelude::*};
use state::outfit::Editor;

/// Starts dragging `joint`'s marker.
pub fn joint_down(event: &ev::PointerEvent, joint: JointId, editor: Editor) {
    event.prevent_default();
    let screen = screen_point(event);
    let angles = |joint| editor.pose.with_untracked(|pose| pose.get(joint));
    let drag = RIGGING.with_borrow(|rigging| {
        let rigging = rigging.as_ref()?;
        let (skeleton, rig) = (&rigging.skeleton, &rigging.rig);
        let bone_of = |joint: JointId| skeleton.index(&joint.marker_bone());
        let marker = bone_of(joint)?;
        let one = |turned: JointId| -> Option<Turn> {
            let bone = bone_of(turned)?;
            Some(Turn::One {
                joint: turned,
                bone,
                start: angles(turned),
                pivot: rig.position(bone),
            })
        };
        let (turn, anchor) = match joint.drag() {
            Drag::Bend => {
                let rest_tip = match joint.tip() {
                    JointTip::Bone(tip) => skeleton.bones[skeleton.index(&tip)?].translation,
                    JointTip::Offset(offset) => add(skeleton.bones[marker].translation, offset),
                };
                (one(joint)?, rig.moved(marker, rest_tip))
            }
            Drag::Swing(parent) => (one(parent)?, rig.position(marker)),
            Drag::Reach(upper, lower) => (
                Turn::Limb {
                    joints: [upper, lower],
                    bones: [bone_of(upper)?, bone_of(lower)?, marker],
                    start: [angles(upper), angles(lower)],
                },
                rig.position(marker),
            ),
        };
        let grab = STATE.with_borrow(|state| {
            state
                .as_ref()
                .and_then(|state| state.scene.point_under(screen?, anchor))
        })?;
        Some(JointDrag {
            editor,
            pointer: event.pointer_id(),
            rig: rig.clone(),
            turn,
            anchor,
            grab,
        })
    });
    if drag.is_some() {
        JOINT_DRAG.set(drag);
        // The canvas follows the pointer from here: see `pointer_move`.
        with_state(|state| {
            let _ = state.canvas.set_pointer_capture(event.pointer_id());
        });
    }
}

/// Where `event` is on the canvas, as fractions from its top-left
/// corner.
pub(super) fn screen_point(event: &ev::MouseEvent) -> Option<[f32; 2]> {
    STATE.with_borrow(|state| {
        let rect = state.as_ref()?.canvas.get_bounding_client_rect();
        (rect.width() > 0.0 && rect.height() > 0.0).then(|| {
            [
                ((f64::from(event.client_x()) - rect.left()) / rect.width()) as f32,
                ((f64::from(event.client_y()) - rect.top()) / rect.height()) as f32,
            ]
        })
    })
}

pub(in crate::stage::browser) fn drag_joint(event: &ev::PointerEvent) {
    let Some(screen) = screen_point(event) else {
        return;
    };
    let turns = JOINT_DRAG.with_borrow(|drag| {
        let drag = drag.as_ref()?;
        let under =
            STATE.with_borrow(|state| state.as_ref()?.scene.point_under(screen, drag.anchor))?;
        let target = add(drag.anchor, sub(under, drag.grab));
        let turns = match drag.turn {
            Turn::One {
                joint,
                bone,
                start,
                pivot,
            } => {
                let from = sub(drag.anchor, pivot);
                vec![(
                    joint,
                    drag.rig.turned(bone, start, from, sub(target, pivot)),
                )]
            }
            Turn::Limb {
                joints,
                bones,
                start,
            } => {
                let [upper, lower] = drag.rig.reach(bones, start, target);
                vec![(joints[0], upper), (joints[1], lower)]
            }
        };
        Some((drag.editor, turns))
    });
    if let Some((editor, turns)) = turns {
        let symmetric = editor.symmetric.get_untracked();
        editor.pose.update(|pose| {
            for (joint, angles) in turns {
                pose.turn(joint, angles.map(f32::round), symmetric);
            }
        });
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
