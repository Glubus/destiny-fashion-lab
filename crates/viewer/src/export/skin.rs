//! The vertices as the vertex shader poses them, on the CPU.

use tgx::Vertices;
use three_d::{InnerSpace, Mat3, Mat4, SquareMatrix, Vec3, Vec4};

/// Positions and normals of `vertices` blended by their bones' matrices,
/// like `gear.vert` does: a vertex without weight, or a bone the skeleton
/// lacks, stays put. `None` is the rest pose.
pub(super) fn posed(vertices: &Vertices, bones: Option<&[Mat4]>) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let normal_at = |at: usize| vertices.normals.get(at).copied().unwrap_or([0.0, 1.0, 0.0]);
    let Some(bones) = bones.filter(|bones| !bones.is_empty()) else {
        let normals = (0..vertices.positions.len()).map(normal_at).collect();
        return (vertices.positions.clone(), normals);
    };
    let bone = |index: u16| {
        bones
            .get(usize::from(index))
            .copied()
            .unwrap_or_else(Mat4::identity)
    };
    let mut positions = Vec::with_capacity(vertices.positions.len());
    let mut normals = Vec::with_capacity(vertices.positions.len());
    for (at, &position) in vertices.positions.iter().enumerate() {
        let skin = vertices.skin.get(at);
        let total = skin.map_or(0.0, |skin| skin.weights.iter().sum::<f32>());
        let blended = match skin {
            Some(skin) if total > 1e-6 => {
                let mut sum = Mat4::from_value(0.0);
                for (index, weight) in skin.bones.into_iter().zip(skin.weights) {
                    sum += bone(index) * weight;
                }
                sum / total
            }
            _ => Mat4::identity(),
        };
        let moved = blended * Vec4::new(position[0], position[1], position[2], 1.0);
        positions.push([moved.x / moved.w, moved.y / moved.w, moved.z / moved.w]);
        let linear = Mat3::from_cols(
            blended.x.truncate(),
            blended.y.truncate(),
            blended.z.truncate(),
        );
        let normal = normal_at(at);
        let turned = linear * Vec3::new(normal[0], normal[1], normal[2]);
        let turned = if turned.magnitude2() > 0.0 {
            turned.normalize()
        } else {
            turned
        };
        normals.push([turned.x, turned.y, turned.z]);
    }
    (positions, normals)
}
