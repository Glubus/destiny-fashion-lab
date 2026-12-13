//! Vertex stream layouts: the attributes of each stride.

use serde::Deserialize;

/// The layouts of every vertex stream of a mesh.
#[derive(Debug, Clone, Deserialize)]
pub struct LayoutDefinition {
    /// One format per vertex stream, in stream order.
    pub formats: Vec<LayoutFormat>,
}

/// The attributes of one vertex stream.
#[derive(Debug, Clone, Deserialize)]
pub struct LayoutFormat {
    /// Attributes in stride order.
    pub elements: Vec<LayoutElement>,
}

/// One vertex attribute.
#[derive(Debug, Clone, Deserialize)]
pub struct LayoutElement {
    /// `_vertex_format_attribute_<type><count>`, e.g. `..._short4`.
    #[serde(rename = "type")]
    pub kind: String,
    /// `_tfx_vb_semantic_<name>`, e.g. `..._position`.
    pub semantic: String,
    /// Tells `texcoord` 0 from `texcoord` 2.
    pub semantic_index: u32,
    /// Integers map to `[-1, 1]` or `[0, 1]`.
    pub normalized: bool,
}
