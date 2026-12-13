//! Bone transforms relative to their parent.

use crate::rig::quaternion::{lerp, nlerp};

/// A bone's transform in its parent's space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Local {
    /// Quaternion `[x, y, z, w]`.
    pub rotation: [f32; 4],
    /// Offset from the parent.
    pub translation: [f32; 3],
}

impl Local {
    /// The transform a fraction `t` of the way from `self` to `other`.
    #[inline]
    pub(super) fn mix(self, other: Self, t: f32) -> Self {
        Self {
            rotation: nlerp(self.rotation, other.rotation, t),
            translation: lerp(self.translation, other.translation, t),
        }
    }
}
