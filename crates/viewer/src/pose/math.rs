//! Rotations of joints: angles, matrices, and back.

use tgx::Bone;
use three_d::{InnerSpace, Mat3, Mat4, Matrix, Quat, SquareMatrix, Vec3, degrees};

/// A bone's frame in the rest pose: from the bone's own axes to the world.
pub(super) fn rest_frame(bone: &Bone) -> Mat4 {
    let [x, y, z, w] = bone.rotation;
    Mat4::from_translation(bone.translation.into()) * Mat4::from(Quat::new(w, x, y, z))
}

pub(super) fn rotation_part(m: Mat4) -> Mat3 {
    Mat3::from_cols(m.x.truncate(), m.y.truncate(), m.z.truncate())
}

/// The shortest turn taking direction `from` to direction `to`.
pub(super) fn arc(from: Vec3, to: Vec3) -> Mat3 {
    if from.magnitude2() < f32::EPSILON || to.magnitude2() < f32::EPSILON {
        return Mat3::identity();
    }
    Mat3::from(Quat::from_arc(from.normalize(), to.normalize(), None))
}

/// The angles of a joint, now `degrees`, turned by `world` in world space;
/// `parent` is the rotation of its parent's matrix. The joint turns in its
/// parent's frame: S = P·T(p)·D·T(-p), so a world turn W of the posed bone
/// gives D' = P⁻¹·W·P·D (P is rigid: its inverse is its transpose).
pub(super) fn turn_under(parent: Mat3, world: Mat3, degrees: [f32; 3]) -> [f32; 3] {
    euler_near(
        parent.transpose() * world * parent * rotation3(degrees),
        degrees,
    )
}

pub(super) fn rotation([x, y, z]: [f32; 3]) -> Mat4 {
    Mat4::from_angle_y(degrees(y)) * Mat4::from_angle_x(degrees(x)) * Mat4::from_angle_z(degrees(z))
}

pub(super) fn rotation3([x, y, z]: [f32; 3]) -> Mat3 {
    Mat3::from_angle_y(degrees(y)) * Mat3::from_angle_x(degrees(x)) * Mat3::from_angle_z(degrees(z))
}

/// The angles of [`rotation`] giving `m`: m = Ry·Rx·Rz, so its row 1 is
/// (cx·sz, cx·cz, −sx) and its column 2 is (sy·cx, −sx, cy·cx).
pub(super) fn euler(m: Mat3) -> [f32; 3] {
    // cgmath matrices are column-major: m.c.r is row r of column c.
    let x = (-m.z.y).clamp(-1.0, 1.0).asin();
    let y = m.z.x.atan2(m.z.z);
    let z = m.x.y.atan2(m.y.y);
    [x, y, z].map(f32::to_degrees)
}

/// The angles of `m` closest to `near`: every turn has two sets of angles,
/// (x, y, z) and (180 − x, y + 180, z + 180); picking the nearer keeps
/// sliders from jumping between them.
pub(super) fn euler_near(m: Mat3, near: [f32; 3]) -> [f32; 3] {
    let [x, y, z] = euler(m);
    let other = [180.0 - x, y + 180.0, z + 180.0].map(wrap_degrees);
    let distance = |angles: [f32; 3]| -> f32 {
        angles
            .iter()
            .zip(near)
            .map(|(a, b)| wrap_degrees(a - b).abs())
            .sum()
    };
    if distance(other) < distance([x, y, z]) {
        other
    } else {
        [x, y, z]
    }
}

/// `degrees` within (−180, 180].
fn wrap_degrees(degrees: f32) -> f32 {
    let wrapped = (degrees + 180.0).rem_euclid(360.0) - 180.0;
    if wrapped <= -180.0 { 180.0 } else { wrapped }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_survive_a_round_trip_through_a_matrix() {
        for angles in [[10.0, -35.0, 60.0], [-80.0, 170.0, -120.0], [0.0, 0.0, 0.0]] {
            let back = euler(rotation3(angles));
            for (a, b) in angles.iter().zip(back) {
                assert!((a - b).abs() < 1e-3, "{angles:?} came back as {back:?}");
            }
        }
    }

    #[test]
    fn turns_keep_the_angles_nearest_the_previous_ones() {
        // A forearm folded past 90° keeps its bend instead of flipping to
        // the other set of angles for the same turn.
        let folded = [-135.0, 20.0, 0.0];
        let back = euler_near(rotation3(folded), folded);
        for (a, b) in folded.iter().zip(back) {
            assert!((a - b).abs() < 1e-3, "{folded:?} came back as {back:?}");
        }
    }
}
