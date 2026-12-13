//! Bungie's Z-up axes to the crate's Y-up axes.
//!
//! Bungie's `(x, y, z)` is stored as `(y, z, x)`. The swap is a rotation,
//! not a mirror, so handedness and quaternion `w` are kept.

/// A Bungie vector in Y-up axes.
pub(crate) const fn y_up<T: Copy>([x, y, z]: [T; 3]) -> [T; 3] {
    [y, z, x]
}

/// A Bungie quaternion `[x, y, z, w]` (or a tangent with its handedness)
/// in Y-up axes.
pub(crate) const fn y_up_w<T: Copy>([x, y, z, w]: [T; 4]) -> [T; 4] {
    [y, z, x, w]
}
