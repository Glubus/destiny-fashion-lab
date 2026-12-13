//! Primitive types of stage parts.

/// How a part's indices form triangles, from its `primitive_type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::geometry) enum Primitive {
    /// `3`: three indices per triangle; the only type drawn double-sided.
    TriangleList,
    /// `5`: every armor part we checked. Restarts at `0xFFFF`, alternates
    /// winding.
    TriangleStrip,
    /// Any other value: stepped like a list, but with the strip's
    /// alternating winding, as the original does.
    Other,
}

impl Primitive {
    /// The primitive of a `primitive_type`.
    pub(in crate::geometry) const fn from_type(primitive_type: u32) -> Self {
        match primitive_type {
            3 => Self::TriangleList,
            5 => Self::TriangleStrip,
            _ => Self::Other,
        }
    }
}
