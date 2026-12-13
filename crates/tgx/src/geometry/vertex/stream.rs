//! Vertex streams: a buffer of fixed-size strides and the attributes in each.

use super::element::Element;
use crate::{
    Container, Error,
    geometry::metadata::RenderMeshData,
    io::bytes::{self, truncated},
};

/// One vertex buffer with its layout.
#[derive(Debug, Clone)]
pub(super) struct Stream<'a> {
    bytes: &'a [u8],
    stride: usize,
    pub(super) elements: Vec<Element>,
}

impl<'a> Stream<'a> {
    /// Every vertex stream of `mesh`, each read with its format in the
    /// first layout definition, like the original.
    ///
    /// # Errors
    /// [`Error::NoLayout`], [`Error::MissingFile`] or [`Error::AttributeType`].
    pub(super) fn read_all(
        container: &Container<'a>,
        mesh: &RenderMeshData,
    ) -> Result<Vec<Self>, Error> {
        let layout = mesh
            .stage_part_vertex_stream_layout_definitions
            .first()
            .ok_or(Error::NoLayout)?;
        mesh.vertex_buffers
            .iter()
            .enumerate()
            .map(|(i, buffer)| {
                let format = layout.formats.get(i).ok_or(Error::NoLayout)?;
                Ok(Self {
                    bytes: container.require(&buffer.file_name)?,
                    stride: buffer.stride_byte_size,
                    elements: Element::parse_all(&format.elements)?,
                })
            })
            .collect()
    }

    /// Whole strides in the buffer; unbounded for a zero stride.
    fn capacity(&self) -> usize {
        self.bytes
            .len()
            .checked_div(self.stride)
            .unwrap_or(usize::MAX)
    }

    /// The strides of the first `count` vertices.
    ///
    /// # Panics
    /// When the buffer holds fewer; see [`check`].
    pub(super) fn vertices(&self, count: usize) -> impl Iterator<Item = &'a [u8]> + use<'a> {
        let (bytes, stride) = (self.bytes, self.stride);
        (0..count).map(move |v| &bytes[v * stride..][..stride])
    }
}

/// Checks that every stream holds `count` vertices and that every element
/// fits in its stride, so that the decoding loop cannot fail.
///
/// Reports the error the original reading order meets first: vertex by
/// vertex, stream by stream, the stride before its elements.
///
/// # Errors
/// [`Error::Truncated`] for a short buffer or an element past its stride.
pub(super) fn check(streams: &[Stream<'_>], count: usize) -> Result<(), Error> {
    if count == 0 {
        return Ok(());
    }
    for stream in streams {
        let first = bytes::slice(stream.bytes, 0, stream.stride, "vertex stride")?;
        for element in &stream.elements {
            element.check(first)?;
        }
    }
    // Later vertices can only run out of buffer: the first stream to run
    // out, at the earliest vertex, is the one reported.
    let short = streams
        .iter()
        .map(|stream| (stream.capacity(), stream))
        .filter(|&(capacity, _)| capacity < count)
        .min_by_key(|&(capacity, _)| capacity);
    match short {
        Some((vertex, stream)) => Err(truncated(
            "vertex stride",
            vertex * stream.stride,
            stream.bytes,
        )),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::metadata::LayoutElement;

    fn stream<'a>(bytes: &'a [u8], stride: usize, kinds: &[&str]) -> Stream<'a> {
        let layout: Vec<LayoutElement> = kinds
            .iter()
            .map(|kind| LayoutElement {
                kind: (*kind).to_owned(),
                semantic: "position".to_owned(),
                semantic_index: 0,
                normalized: false,
            })
            .collect();
        Stream {
            bytes,
            stride,
            elements: Element::parse_all(&layout).expect("known types"),
        }
    }

    fn truncation(result: Result<(), Error>) -> (&'static str, usize, usize) {
        match result {
            Err(Error::Truncated { what, offset, len }) => (what, offset, len),
            other => panic!("expected a truncation, got {other:?}"),
        }
    }

    #[test]
    fn reports_the_earliest_vertex_past_a_buffer() {
        let long = [0; 16];
        let short = [0; 6];
        let streams = [
            stream(&long, 4, &["ubyte4"]),
            stream(&short, 2, &["short1"]),
        ];
        assert!(check(&streams, 3).is_ok());
        // Vertex 3 is past the second buffer, vertex 4 past the first.
        assert_eq!(truncation(check(&streams, 5)), ("vertex stride", 6, 6));
    }

    #[test]
    fn reports_elements_past_their_stride_before_short_buffers() {
        let bytes = [0; 8];
        let streams = [stream(&bytes, 4, &["short1", "short2"])];
        assert_eq!(truncation(check(&streams, 9)), ("vertex attribute", 2, 4));
        assert!(check(&streams, 0).is_ok(), "no vertex reads nothing");
    }

    #[test]
    fn zero_strides_hold_any_count() {
        let streams = [stream(&[], 0, &[])];
        assert!(check(&streams, 1000).is_ok());
        assert_eq!(
            streams[0].vertices(2).collect::<Vec<_>>(),
            [&[] as &[u8]; 2]
        );
    }
}
