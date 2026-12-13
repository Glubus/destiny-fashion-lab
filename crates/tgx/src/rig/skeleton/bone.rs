//! One bone of the skeleton.

/// A bone in its rest pose, in object space, Y up like [`crate::Vertices`].
#[derive(Debug, Clone, PartialEq)]
pub struct Bone {
    /// Bone name, e.g. `b_pelvis`.
    pub name: String,
    /// Index of the parent bone; always lower than the bone's own.
    pub parent: Option<usize>,
    /// Quaternion `[x, y, z, w]`.
    pub rotation: [f32; 4],
    /// Position in object space.
    pub translation: [f32; 3],
    /// Uniform scale.
    pub scale: f32,
}
