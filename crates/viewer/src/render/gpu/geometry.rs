//! Vertex buffers and part geometry: the triangles of one stage part over
//! its mesh's shared vertices.

use std::{cell::Cell, rc::Rc};

use tgx::{Part, PartKey, Vertices};
use three_d::{
    AxisAlignedBoundingBox, ColorTexture, Context, DepthTexture, Effect, ElementBuffer, Geometry,
    GeometryId, Light, Mat4, Material, Program, RenderStates, SquareMatrix, Vec2, Vec3, Vec4,
    VertexBuffer, Viewer, render_with_effect, render_with_material,
};

use crate::pose::SharedBones;
use crate::render::materials::gear::report_shader_error;

/// Custom shader id, in the range three-d leaves to users.
const GEOMETRY_ID: u16 = 0x0100;
/// How far a pose may move a part out of its rest bounds, in meters:
/// three-d culls (and fits shadows to) the bounds, which do not follow
/// the pose.
const POSE_MARGIN: f32 = 0.6;

/// Vertex buffers shared by the parts of a render mesh.
pub(crate) struct MeshBuffers {
    positions: VertexBuffer<Vec3>,
    normals: VertexBuffer<Vec3>,
    tangents: VertexBuffer<Vec4>,
    uvs: VertexBuffer<Vec2>,
    uvs2: VertexBuffer<Vec2>,
    slots: VertexBuffer<f32>,
    /// From the data-driven vertex buffer, for the game's shaders.
    colors: VertexBuffer<Vec4>,
    bones: VertexBuffer<Vec4>,
    weights: VertexBuffer<Vec4>,
    /// In the rest pose.
    aabb: AxisAlignedBoundingBox,
    /// Height of each vertex in the rest pose.
    heights: Vec<f32>,
}

impl MeshBuffers {
    pub(crate) fn new(context: &Context, v: &Vertices) -> Self {
        let positions: Vec<Vec3> = v.positions.iter().map(|&p| Vec3::from(p)).collect();
        Self {
            aabb: AxisAlignedBoundingBox::new_with_positions(&positions),
            heights: positions.iter().map(|p| p.y).collect(),
            positions: VertexBuffer::new_with_data(context, &positions),
            normals: buffer(context, &v.normals, |&n| Vec3::from(n)),
            tangents: buffer(context, &v.tangents, |&t| Vec4::from(t)),
            bones: buffer(context, &v.skin, |s| Vec4::from(s.bones.map(f32::from))),
            weights: buffer(context, &v.skin, |s| Vec4::from(s.weights)),
            uvs: buffer(context, &v.uv0, |&t| Vec2::from(t)),
            uvs2: buffer(context, &v.uv2, |&t| Vec2::from(t)),
            slots: buffer(context, &v.dye_slots, |&s| f32::from(s)),
            colors: buffer(context, &v.colors, |&c| Vec4::from(c)),
        }
    }
}

/// A vertex buffer of `source` converted by `convert`.
fn buffer<'a, S: 'a, T: three_d::BufferDataType>(
    context: &Context,
    source: impl IntoIterator<Item = &'a S>,
    convert: impl Fn(&S) -> T,
) -> VertexBuffer<T> {
    VertexBuffer::new_with_data(
        context,
        &source.into_iter().map(convert).collect::<Vec<_>>(),
    )
}

/// Binds a vertex attribute unless the compiler dropped it.
fn use_attribute<T: three_d::BufferDataType>(
    program: &Program,
    name: &str,
    buffer: &VertexBuffer<T>,
) {
    if program.requires_attribute(name) {
        program.use_vertex_attribute(name, buffer);
    }
}

/// Where a weapon is: model to world, `None` while hidden.
pub(crate) type SharedMount = Rc<Cell<Option<Mat4>>>;

/// How a part follows the guardian.
#[derive(Clone)]
pub(crate) enum Placement {
    /// Skinned to the skeleton: armor.
    Skinned(SharedBones),
    /// Rigid, wherever the mount says: a weapon in hand. `rest` is a rest
    /// pose bone texture, so that the weapon's own skin weights do nothing.
    Mounted {
        mount: SharedMount,
        rest: SharedBones,
    },
}

/// The triangles of one stage part over its mesh's shared vertices.
pub(crate) struct PartGeometry {
    context: Context,
    buffers: Rc<MeshBuffers>,
    indices: ElementBuffer<u32>,
    placement: Placement,
    /// Which part of its item it is, for the cross-item rules.
    pub(crate) key: PartKey,
    /// Whether the cross-item rules let it show: a part reading a channel
    /// no equipped item broadcasts is discarded whole in game.
    pub(crate) drawn: bool,
    /// The highest vertex of the part in the rest pose, in meters.
    pub(crate) top: f32,
}

impl PartGeometry {
    pub(crate) fn new(
        context: &Context,
        buffers: &Rc<MeshBuffers>,
        part: &Part,
        placement: &Placement,
        key: PartKey,
    ) -> Self {
        Self {
            context: context.clone(),
            buffers: buffers.clone(),
            indices: ElementBuffer::new_with_data(context, &part.triangles),
            placement: placement.clone(),
            key,
            drawn: true,
            top: part
                .triangles
                .iter()
                .filter_map(|&index| buffers.heights.get(index as usize))
                .copied()
                .fold(f32::MIN, f32::max),
        }
    }

    /// The bounds of the vertices in the rest pose.
    pub(crate) fn rest_aabb(&self) -> AxisAlignedBoundingBox {
        self.buffers.aabb
    }

    fn model(&self) -> Mat4 {
        match &self.placement {
            Placement::Skinned(_) => Mat4::identity(),
            Placement::Mounted { mount, .. } => mount.get().unwrap_or_else(Mat4::identity),
        }
    }

    /// Bounds for culling and shadows: skinned parts get their rest bounds
    /// widened for poses, mounted ones their bounds where they are.
    fn posed_aabb(&self) -> AxisAlignedBoundingBox {
        let mut aabb = self.buffers.aabb;
        if aabb.is_empty() {
            return aabb;
        }
        match &self.placement {
            Placement::Skinned(_) => {
                let margin = Vec3::new(POSE_MARGIN, POSE_MARGIN, POSE_MARGIN);
                AxisAlignedBoundingBox::new_with_positions(&[
                    aabb.min() - margin,
                    aabb.max() + margin,
                ])
            }
            Placement::Mounted { .. } => {
                aabb.transform(self.model());
                aabb
            }
        }
    }
}

impl Geometry for PartGeometry {
    fn draw(&self, viewer: &dyn Viewer, program: &Program, render_states: RenderStates) {
        program.use_uniform("viewProjection", viewer.projection() * viewer.view());
        let model = self.model();
        program.use_uniform("modelMatrix", model);
        // Rigid: the rotation part carries normals as it is.
        program.use_uniform_if_required("normalMatrix", model);
        let b = &self.buffers;
        program.use_vertex_attribute("position", &b.positions);
        use_attribute(program, "normal", &b.normals);
        use_attribute(program, "tangent", &b.tangents);
        use_attribute(program, "uv_coordinates", &b.uvs);
        use_attribute(program, "uv2", &b.uvs2);
        use_attribute(program, "slot", &b.slots);
        use_attribute(program, "color", &b.colors);
        use_attribute(program, "bones", &b.bones);
        use_attribute(program, "weights", &b.weights);
        match &self.placement {
            Placement::Skinned(bones) | Placement::Mounted { rest: bones, .. } => {
                bones.borrow().use_uniforms(program);
            }
        }
        program.draw_elements(render_states, viewer.viewport(), &self.indices);
    }

    fn vertex_shader_source(&self) -> String {
        include_str!("../../shaders/gear.vert").to_owned()
    }

    fn id(&self) -> GeometryId {
        GeometryId(GEOMETRY_ID)
    }

    fn render_with_material(
        &self,
        material: &dyn Material,
        viewer: &dyn Viewer,
        lights: &[&dyn Light],
    ) {
        if let Err(error) = render_with_material(&self.context, viewer, self, material, lights) {
            report_shader_error(&error);
        }
    }

    fn render_with_effect(
        &self,
        effect: &dyn Effect,
        viewer: &dyn Viewer,
        lights: &[&dyn Light],
        color_texture: Option<ColorTexture>,
        depth_texture: Option<DepthTexture>,
    ) {
        if let Err(error) = render_with_effect(
            &self.context,
            viewer,
            self,
            effect,
            lights,
            color_texture,
            depth_texture,
        ) {
            report_shader_error(&error);
        }
    }

    fn aabb(&self) -> AxisAlignedBoundingBox {
        self.posed_aabb()
    }
}
