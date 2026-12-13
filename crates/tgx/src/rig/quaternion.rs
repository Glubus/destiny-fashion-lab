//! Quaternion and vector math, quaternions as `[x, y, z, w]`.

/// The inverse of a unit quaternion.
pub(super) const fn conjugate([x, y, z, w]: [f32; 4]) -> [f32; 4] {
    [-x, -y, -z, w]
}

/// Hamilton product `a·b`: `b` first, then `a`.
#[inline]
pub(super) fn multiply([ax, ay, az, aw]: [f32; 4], [bx, by, bz, bw]: [f32; 4]) -> [f32; 4] {
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// `v` turned by the unit quaternion `q`.
pub(super) fn rotate(q: [f32; 4], [vx, vy, vz]: [f32; 3]) -> [f32; 3] {
    let [x, y, z, _] = multiply(multiply(q, [vx, vy, vz, 0.0]), conjugate(q));
    [x, y, z]
}

/// Normalized linear interpolation from `a` to `b`, the short way round:
/// a quaternion and its negative are one turn.
#[inline]
pub(super) fn nlerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let dot: f32 = a.iter().zip(b).map(|(a, b)| a * b).sum();
    let sign = if dot < 0.0 { -1.0 } else { 1.0 };
    let mut out = [0.0; 4];
    for (out, (a, b)) in out.iter_mut().zip(a.iter().zip(b)) {
        *out = a + (sign * b - a) * t;
    }
    let length = out.iter().map(|v| v * v).sum::<f32>().sqrt();
    if length > f32::EPSILON {
        out = out.map(|v| v / length);
    }
    out
}

/// Linear interpolation from `a` to `b`.
#[inline]
pub(super) fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let mut out = [0.0; 3];
    for (out, (a, b)) in out.iter_mut().zip(a.iter().zip(b)) {
        *out = a + (b - a) * t;
    }
    out
}

/// `a - b`.
pub(super) fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_a_quarter_turn() {
        let half = 0.5_f32.sqrt();
        // A quarter turn about z sends x to y.
        let [x, y, z] = rotate([0.0, 0.0, half, half], [1.0, 0.0, 0.0]);
        assert!(x.abs() < 1e-6 && (y - 1.0).abs() < 1e-6 && z.abs() < 1e-6);
    }

    #[test]
    fn nlerp_takes_the_short_way() {
        let identity = [0.0, 0.0, 0.0, 1.0];
        let negated = [0.0, 0.0, 0.0, -1.0];
        assert_eq!(nlerp(identity, negated, 0.5), identity);
    }
}
