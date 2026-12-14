use super::joints::{JointId, Side, mirrored};
use super::presets::{CROSSED_LEGS, FINGERS, HAND_ON_HIP, PRESENTING, Preset, RELAXED};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Angles set on skeleton bones; bones not listed keep the rest pose.
/// Saved with outfits as a map of bone name to angles.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PoseAngles(BTreeMap<String, [f32; 3]>);

impl PoseAngles {
    /// The angles of `preset`.
    #[must_use]
    pub fn preset(preset: Preset) -> Self {
        let ready = match preset {
            Preset::Reset => return Self::default(),
            Preset::Relaxed => &RELAXED,
            Preset::HandOnHip => &HAND_ON_HIP,
            Preset::CrossedLegs => &CROSSED_LEGS,
            Preset::Presenting => &PRESENTING,
        };
        let mut angles = Self(
            ready
                .joints
                .iter()
                .map(|&(bone, angles)| (bone.to_owned(), angles))
                .collect(),
        );
        for (side, curl) in [Side::Left, Side::Right]
            .into_iter()
            .zip(ready.curl.into_iter().flatten())
        {
            for finger in FINGERS {
                angles.write(format!("{}{finger}", side.prefix()), [curl, 0.0, 0.0]);
            }
        }
        angles
    }

    /// The joint's angles: those of its first bone.
    #[must_use]
    pub fn get(&self, joint: JointId) -> [f32; 3] {
        self.0
            .get(&joint.marker_bone())
            .copied()
            .unwrap_or_default()
    }

    /// Sets one axis of `joint`; `symmetric` mirrors the joint onto the
    /// other side of the body.
    pub fn set(&mut self, joint: JointId, axis: usize, degrees: f32, symmetric: bool) {
        let mut angles = self.get(joint);
        angles[axis] = degrees;
        self.turn(joint, angles, symmetric);
    }

    /// Sets every angle of `joint`; `symmetric` as in [`Self::set`].
    pub fn turn(&mut self, joint: JointId, angles: [f32; 3], symmetric: bool) {
        for bone in joint.bones() {
            self.write(bone, angles);
        }
        if symmetric && let Some(mirror) = joint.mirror() {
            for bone in mirror.bones() {
                self.write(bone, mirrored(angles));
            }
        }
    }

    fn write(&mut self, bone: String, angles: [f32; 3]) {
        if angles == [0.0; 3] {
            self.0.remove(&bone);
        } else {
            self.0.insert(bone, angles);
        }
    }

    /// The pose turning each of `joints`' bones.
    pub fn from_joints(joints: impl IntoIterator<Item = (String, [f32; 3])>) -> Self {
        let mut angles = Self::default();
        for (bone, degrees) in joints {
            angles.write(bone, degrees);
        }
        angles
    }

    /// Bone name and angles of every turned bone.
    pub fn bones(&self) -> impl Iterator<Item = (&str, [f32; 3])> {
        self.0.iter().map(|(bone, &angles)| (bone.as_str(), angles))
    }
}
