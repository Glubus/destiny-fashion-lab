//! Rest pose and root motion of a clip.

use super::Local;
use crate::{
    Skeleton,
    rig::quaternion::{conjugate, multiply, rotate, sub},
};

/// Each bone's rest transform in its parent's space.
pub(super) fn rest_locals(skeleton: &Skeleton) -> Vec<Local> {
    skeleton
        .bones
        .iter()
        .map(|bone| {
            let object = Local {
                rotation: bone.rotation,
                translation: bone.translation,
            };
            let Some(parent) = bone.parent else {
                return object;
            };
            let parent = &skeleton.bones[parent];
            let inverse = conjugate(parent.rotation);
            let offset = sub(bone.translation, parent.translation);
            Local {
                rotation: multiply(inverse, bone.rotation),
                translation: rotate(inverse, offset),
            }
        })
        .collect()
}

/// Moves bone `root` so that its horizontal positions average to `rest`:
/// the guardian sways around the spot instead of drifting off it. Height is
/// kept.
///
/// `frames` holds `bone_count` locals per frame.
pub(super) fn center(frames: &mut [Local], bone_count: usize, root: usize, rest: [f32; 3]) {
    let count = (frames.len() / bone_count) as f32;
    let mean = |axis: usize| {
        frames
            .iter()
            .skip(root)
            .step_by(bone_count)
            .map(|local| local.translation[axis])
            .sum::<f32>()
            / count
    };
    let shift = [rest[0] - mean(0), 0.0, rest[2] - mean(2)];
    for local in frames.iter_mut().skip(root).step_by(bone_count) {
        for (value, shift) in local.translation.iter_mut().zip(shift) {
            *value += shift;
        }
    }
}
