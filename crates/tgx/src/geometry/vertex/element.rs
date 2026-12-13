//! Vertex attributes at fixed offsets in a stride.

use super::value_type::ValueType;
use crate::{Error, geometry::metadata::LayoutElement, io::bytes};

/// What the decoder does with an attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Semantic {
    Position,
    Normal,
    Tangent,
    Texcoord0,
    Texcoord2,
    BlendIndices,
    BlendWeight,
    Ignored,
}

impl Semantic {
    fn parse(name: &str, index: u32) -> Self {
        let name = name.strip_prefix("_tfx_vb_semantic_").unwrap_or(name);
        match (name, index) {
            ("position", _) => Self::Position,
            ("normal", _) => Self::Normal,
            ("tangent", _) => Self::Tangent,
            ("texcoord", 0) => Self::Texcoord0,
            ("texcoord", 2) => Self::Texcoord2,
            ("blendindices", _) => Self::BlendIndices,
            ("blendweight", _) => Self::BlendWeight,
            _ => Self::Ignored,
        }
    }
}

/// One attribute of a vertex stream, at a fixed offset in each stride.
#[derive(Debug, Clone, Copy)]
pub(super) struct Element {
    pub(super) semantic: Semantic,
    pub(super) ty: ValueType,
    /// Components read, at most 4.
    count: usize,
    normalized: bool,
    offset: usize,
}

impl Element {
    /// The elements of one vertex stream. Offsets accumulate element sizes:
    /// the `offset` field of the metadata is not reliable.
    ///
    /// # Errors
    /// [`Error::AttributeType`] for an unknown type.
    pub(super) fn parse_all(layout: &[LayoutElement]) -> Result<Vec<Self>, Error> {
        let mut offset = 0_usize;
        layout
            .iter()
            .map(|element| {
                let (decoded, size) = Self::parse(element, offset)?;
                offset = offset.saturating_add(size);
                Ok(decoded)
            })
            .collect()
    }

    /// The element at `offset`, and the bytes it spans in the stride.
    fn parse(element: &LayoutElement, offset: usize) -> Result<(Self, usize), Error> {
        let type_name = element
            .kind
            .strip_prefix("_vertex_format_attribute_")
            .unwrap_or(&element.kind);
        let (ty, count) = ValueType::parse_with_count(type_name)
            .ok_or_else(|| Error::AttributeType(element.kind.clone()))?;
        let decoded = Self {
            semantic: Semantic::parse(&element.semantic, element.semantic_index),
            ty,
            count: count.min(4),
            normalized: element.normalized,
            offset,
        };
        Ok((decoded, count.saturating_mul(ty.size())))
    }

    /// Bytes read from each stride.
    #[inline]
    const fn byte_len(&self) -> usize {
        self.count * self.ty.size()
    }

    /// Checks the element fits in `stride`.
    ///
    /// # Errors
    /// [`Error::Truncated`] when it does not.
    pub(super) fn check(&self, stride: &[u8]) -> Result<(), Error> {
        bytes::slice(stride, self.offset, self.byte_len(), "vertex attribute").map(drop)
    }

    /// The raw components in `stride`, zero past [`Self::count`].
    ///
    /// # Panics
    /// When the element does not fit in `stride`; see [`Self::check`].
    #[inline]
    pub(super) fn read(&self, stride: &[u8]) -> [f64; 4] {
        let size = self.ty.size();
        let bytes = &stride[self.offset..self.offset + self.byte_len()];
        let mut values = [0.0; 4];
        for (value, chunk) in values.iter_mut().zip(bytes.chunks_exact(size)) {
            *value = self.ty.read(chunk);
        }
        values
    }

    /// `values` normalized when the element is.
    #[inline]
    pub(super) fn normalized(&self, values: [f64; 4]) -> [f64; 4] {
        if self.normalized {
            values.map(|v| self.ty.normalize(v))
        } else {
            values
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(kind: &str, semantic: &str, index: u32) -> LayoutElement {
        LayoutElement {
            kind: format!("_vertex_format_attribute_{kind}"),
            semantic: format!("_tfx_vb_semantic_{semantic}"),
            semantic_index: index,
            normalized: true,
        }
    }

    #[test]
    fn offsets_accumulate_declared_sizes() {
        let elements = Element::parse_all(&[
            layout("float6", "position", 0),
            layout("short2", "texcoord", 2),
            layout("ubyte4", "texcoord", 1),
        ])
        .expect("known types");
        let offsets: Vec<usize> = elements.iter().map(|e| e.offset).collect();
        // The first element declares 6 floats but only 4 are read.
        assert_eq!(offsets, [0, 24, 28]);
        assert_eq!(elements[0].count, 4);
        let semantics: Vec<Semantic> = elements.iter().map(|e| e.semantic).collect();
        assert_eq!(
            semantics,
            [Semantic::Position, Semantic::Texcoord2, Semantic::Ignored]
        );
    }

    #[test]
    fn reads_and_normalizes_components() {
        let elements = Element::parse_all(&[layout("short2", "texcoord", 0)]).expect("known type");
        let element = elements[0];
        let stride = [i16::MAX.to_le_bytes(), (-1_i16).to_le_bytes()].concat();
        let raw = element.read(&stride);
        assert_eq!(raw, [32767.0, -1.0, 0.0, 0.0]);
        assert_eq!(element.normalized(raw)[0], 1.0);
        assert!(element.check(&stride[..3]).is_err());
    }

    #[test]
    fn rejects_unknown_types() {
        assert!(matches!(
            Element::parse_all(&[layout("half2", "position", 0)]),
            Err(Error::AttributeType(_))
        ));
    }
}
