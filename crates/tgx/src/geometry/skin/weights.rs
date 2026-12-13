//! The skin of one vertex.

/// Bones moving a vertex and their weights; unused entries weigh 0.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Skin {
    /// Indices into the skeleton's bones.
    pub bones: [u16; 4],
    /// Weight of each bone.
    pub weights: [f32; 4],
}
