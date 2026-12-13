//! Converts a part's index range to a triangle list.

use std::ops::Range;

use super::Primitive;

/// Index value that restarts a triangle strip.
const STRIP_RESTART: u16 = 0xFFFF;

/// The triangles of `range` of `indices`, as a triangle list.
///
/// Strips restart at `0xFFFF` and alternate winding. Stops at the first
/// triangle reaching past `indices` or naming a vertex past `vertex_count`,
/// without that triangle.
pub(in crate::geometry) fn triangulate(
    indices: &[u16],
    range: Range<usize>,
    primitive: Primitive,
    vertex_count: usize,
) -> Vec<u32> {
    let (faces, step) = match primitive {
        Primitive::TriangleStrip => (range.len().saturating_sub(2), 1),
        Primitive::TriangleList | Primitive::Other => (range.len(), 3),
    };
    // The declared count is not trusted for the reservation.
    let mut triangles = Vec::with_capacity(faces.min(indices.len()) * 3 / step);
    let mut odd = false;
    for face in (0..faces).step_by(step) {
        let first = range.start + face;
        let Some(&[a, b, c]) = indices.get(first..).and_then(<[u16]>::first_chunk) else {
            break;
        };
        if [a, b, c].contains(&STRIP_RESTART) {
            odd = false;
            continue;
        }
        let triangle = if odd && primitive != Primitive::TriangleList {
            [b, a, c]
        } else {
            [a, b, c]
        };
        if triangle.iter().any(|&v| usize::from(v) >= vertex_count) {
            break;
        }
        triangles.extend(triangle.map(u32::from));
        odd = !odd;
    }
    triangles
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(indices: &[u16]) -> Range<usize> {
        0..indices.len()
    }

    #[test]
    fn strips_alternate_winding_and_restart() {
        let indices = [0, 1, 2, 3, STRIP_RESTART, 4, 5, 6, 7];
        let triangles = triangulate(&indices, all(&indices), Primitive::TriangleStrip, 8);
        assert_eq!(
            triangles,
            [
                0, 1, 2, // even
                2, 1, 3, // odd: first two swapped
                4, 5, 6, // restart resets to even
                6, 5, 7,
            ]
        );
    }

    #[test]
    fn lists_keep_winding_and_honor_the_range() {
        let indices = [9, 9, 9, 0, 1, 2, 2, 1, 3];
        let triangles = triangulate(&indices, 3..9, Primitive::TriangleList, 4);
        assert_eq!(triangles, [0, 1, 2, 2, 1, 3]);
    }

    #[test]
    fn other_primitives_step_like_lists_but_alternate_winding() {
        let indices = [0, 1, 2, 2, 1, 3];
        let triangles = triangulate(&indices, all(&indices), Primitive::Other, 4);
        assert_eq!(triangles, [0, 1, 2, 1, 2, 3]);
    }

    #[test]
    fn stops_at_the_first_vertex_out_of_range() {
        let indices = [0, 1, 2, 3, 9, 4];
        let triangles = triangulate(&indices, all(&indices), Primitive::TriangleStrip, 5);
        assert_eq!(triangles, [0, 1, 2, 2, 1, 3]);
    }

    #[test]
    fn stops_where_the_index_buffer_ends() {
        let indices = [0, 1, 2, 3];
        let triangles = triangulate(&indices, 0..9, Primitive::TriangleList, 4);
        assert_eq!(triangles, [0, 1, 2]);
    }
}
