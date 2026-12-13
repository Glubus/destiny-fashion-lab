//! Mesh bounds.

use serde::Deserialize;

/// Axis-aligned bounds in Bungie's space (Z up), in meters.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[expect(missing_docs, reason = "self-describing bounds")]
pub struct BoundingVolume {
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
    pub min_z: f32,
    pub max_z: f32,
}
