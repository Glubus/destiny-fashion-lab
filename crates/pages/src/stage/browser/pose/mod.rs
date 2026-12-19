pub(in crate::stage::browser) mod animation;
pub(in crate::stage::browser) mod export;
pub(in crate::stage::browser) mod preview;

use crate::stage::Markers;
use crate::stage::browser::scene::render::redraw;
use crate::stage::browser::state::{PLAYBACK, POSE, RIGGING, with_state};
use dfl_types::pose::PoseAngles;
use viewer::{Joint, Pose, Rig, Scene};

/// Asks for the pose the editor holds.
pub fn set_pose(angles: &dfl_types::pose::PoseAngles) {
    POSE.set(pose_of(angles));
    apply_pose();
}

pub fn pose_of(angles: &dfl_types::pose::PoseAngles) -> Pose {
    let joints = angles
        .bones()
        .map(|(bone, degrees)| Joint {
            bone: bone.to_owned(),
            degrees,
        })
        .collect();
    Pose { joints }
}

pub(in crate::stage::browser) fn apply_pose() {
    update_rig();
    redraw();
}

/// Puts the guardian in the pose of the moment: the animation's frame,
/// or the editor's pose.
pub(in crate::stage::browser) fn update_rig() {
    RIGGING.with_borrow_mut(|rigging| {
        let Some(rigging) = rigging else {
            return;
        };
        let animated = PLAYBACK.with_borrow(|playback| {
            let clip = playback.clip()?;
            Some(Rig::animated(
                &rigging.skeleton,
                &clip.at(playback.position),
            ))
        });
        rigging.rig =
            animated.unwrap_or_else(|| POSE.with_borrow(|pose| Rig::new(&rigging.skeleton, pose)));
        with_state(|state| state.scene.set_pose(Some(&rigging.rig)));
    });
}

/// The pose of the frame on the stage.
pub fn frozen_pose() -> Option<PoseAngles> {
    RIGGING.with_borrow(|rigging| {
        let rigging = rigging.as_ref()?;
        Some(PoseAngles::from_joints(
            rigging
                .rig
                .joints(&rigging.skeleton)
                .into_iter()
                .map(|joint| (joint.bone, joint.degrees)),
        ))
    })
}

/// Where the joints showed in the frame just drawn.
pub(in crate::stage::browser) fn marker_positions(scene: &Scene) -> Markers {
    RIGGING.with_borrow(|rigging| {
        rigging.as_ref().map_or_else(Vec::new, |rigging| {
            rigging
                .markers
                .iter()
                .map(|bone| bone.and_then(|b| scene.screen_position(rigging.rig.position(b))))
                .collect()
        })
    })
}
