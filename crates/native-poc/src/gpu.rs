#![expect(
    clippy::too_many_arguments,
    reason = "a frame's knobs and a batch's maps: arguments the renderer takes"
)]
#![expect(
    clippy::collapsible_if,
    reason = "the passes read with their conditions on their own lines"
)]
//! The wgpu renderer: one PBR gear pipeline with the full D2 material state
//! (plates, dye layers, detail textures) bound per batch, depth-tested
//! triangles drawn straight from the decoded TGX parts.

/// The byte ranges of up to four layers, per debug map.
type LayerRanges = (f64, f64, f64, f64);

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::error::Error;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use tgx::DyeAnimations;
use wgpu::util::DeviceExt;

use crate::item::{MAX_BONES, Material, Scene, Stage, Vertex};
use crate::log::{detail, say};
use crate::math::{Camera, multiply, normalize, rest_frame, transform_direction, transform_point};
use crate::ssao::Ssao;
use crate::studio::Studio;
use viewer::Image;

const SHADER: &str = concat!(
    include_str!("studio_uniform.wgsl"),
    include_str!("bones.wgsl"),
    include_str!("scene.wgsl")
);

/// The gear shader, for the SSAO depth pre-pass's vertex stage.
pub(crate) fn gear_shader() -> &'static str {
    SHADER
}

const WHITE: [u8; 4] = [235, 235, 235, 255];
const FLAT_NORMAL: [u8; 4] = [128, 128, 255, 255];
const GRAY: [u8; 4] = [128, 128, 128, 255];
const NO_DYE_SLOT: [u8; 4] = [0, 0, 0, 0];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DyeLayerUniform {
    color: [f32; 4],
    emissive: [f32; 4],
    params: [f32; 4],
    advanced: [f32; 4],
    detail_diffuse: [f32; 4],
    detail_normal: [f32; 4],
    wear_remap: [f32; 4],
    worn_color: [f32; 4],
    worn_params: [f32; 4],
    roughness_remap: [f32; 4],
    worn_roughness_remap: [f32; 4],
}

impl From<tgx::DyeLayer> for DyeLayerUniform {
    fn from(layer: tgx::DyeLayer) -> Self {
        let vec3 = |c: [f32; 3]| [c[0], c[1], c[2], 1.0];
        Self {
            color: vec3(layer.color),
            emissive: vec3(layer.emissive_color),
            params: layer.params,
            advanced: layer.advanced_params,
            detail_diffuse: layer.detail_diffuse_transform,
            detail_normal: layer.detail_normal_transform,
            wear_remap: layer.wear_remap,
            worn_color: vec3(layer.worn_color),
            worn_params: layer.worn_params,
            roughness_remap: layer.roughness_remap,
            worn_roughness_remap: layer.worn_roughness_remap,
        }
    }
}

/// The bone matrices of the frame, as `bones.wgsl` declares them.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BonesUniform {
    matrices: [[[f32; 4]; 4]; MAX_BONES],
    count: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MaterialUniform {
    layers: [DyeLayerUniform; 6],
    flags: [f32; 4],
    /// Rows of the iridescence lookup that hold data, a bit per id.
    iridescence_rows: [u32; 4],
    /// x: iridescence on, y: plate-less (undyed) shading, z: sheet,
    /// w: self-shadow eligible.
    options: [f32; 4],
    /// Batch id, for the flat id map of the audit.
    debug_id: [f32; 4],
}

/// The game material of one batch: its program's pipeline, constants and
/// textures, on the shared studio, camera and bones.
struct GameDraw {
    pipeline: Arc<wgpu::RenderPipeline>,
    bind: wgpu::BindGroup,
    cb0: wgpu::Buffer,
    cb7: wgpu::Buffer,
    cb12: wgpu::Buffer,

    effect: tgx::Effect,
    table: Arc<tgx::EffectTable>,
}

/// Every game material of the scene shares one layout and its programs'
/// pipelines, built on first use.
struct GameLayout {
    group0: wgpu::BindGroupLayout,
    group1: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    pipelines: RefCell<HashMap<usize, Arc<wgpu::RenderPipeline>>>,
}

/// Which flat diagnostic map a frame draws, if any.
#[derive(Clone, Copy, PartialEq)]
enum Map {
    Off,
    Ids,
    Normals,
}

pub struct GpuBatch {
    pub(crate) vertices: wgpu::Buffer,
    pub(crate) vertex_count: u32,
    pub(crate) bind_group: wgpu::BindGroup,
    pub(crate) stage: Stage,
    /// Stage-7 card, drawn unlit and added.
    emissive: bool,
    /// The batch's vertices, for the pose diagnostic.
    positions: Vec<Vertex>,
    /// Audit: item, geometry, material source, triangles and bind bbox.
    item: String,
    geometry: usize,
    origin: String,
    triangles: u32,
    low: [f32; 3],
    high: [f32; 3],
    diffuse: String,
    undyed: bool,
    /// Centre of the batch's bounding box, to sort glows by eye distance.
    centre: [f32; 3],
    material: Arc<Material>,
    /// The material's uniform, rewritten every frame when a dye moves.
    uniform: MaterialUniform,
    /// The game material, when the part has one.
    game: Option<GameDraw>,
    animated: bool,
    material_buffer: wgpu::Buffer,
    _textures: Vec<wgpu::TextureView>,
}

pub struct GpuScene {
    batches: Vec<GpuBatch>,
    animations: Option<Arc<DyeAnimations>>,
    skeleton: Option<Arc<tgx::Skeleton>>,
    clip: Option<Arc<tgx::Clip>>,
    /// The static pose, and its matrices once computed: a preset costs the
    /// skeleton walk once, never per frame.
    pose: Option<viewer::Pose>,
    pose_bones: Cell<Option<BonesUniform>>,
    /// CPU time the last pose evaluation took, in microseconds.
    pose_micros: Cell<f32>,
    /// The pose diagnostics have been printed.
    reported: Cell<bool>,
    /// The weapon's batches.
    weapon: Vec<usize>,
    /// The grip bone's world frame in the rest pose.
    grip_rest: Option<[[f32; 4]; 4]>,
}

impl GpuScene {
    /// The bones of the frame: the clip at `time` when one plays, else the
    /// static pose (computed once), else `None` for the bind pose.
    fn uniforms(&self, time: f32) -> Option<BonesUniform> {
        let skeleton = self.skeleton.as_ref()?;
        if let Some(clip) = &self.clip {
            return Some(pose_uniform(skeleton, clip, time));
        }
        let pose = self.pose.as_ref()?;
        if let Some(bones) = self.pose_bones.get() {
            return Some(bones);
        }
        let bones = rig_uniform(&viewer::Rig::new(skeleton, pose));
        self.pose_bones.set(Some(bones));
        Some(bones)
    }

    /// The grip bone's world frame at `time`: the weapon's model matrix.
    fn grip(&self, time: f32) -> Option<[[f32; 4]; 4]> {
        let skeleton = self.skeleton.as_ref()?;
        let index = skeleton.index("b_r_grip")?;
        let bone = skeleton.bones.get(index)?;
        let frame = rest_frame(bone.translation, bone.rotation);
        let to_posed = match self.uniforms(time) {
            Some(uniform) => uniform.matrices[index],
            None => return self.grip_rest,
        };
        Some(multiply(to_posed, frame))
    }

    /// One row per batch, for the batch audit: item, geometry, queue,
    /// material source, triangles and bind-pose bbox.
    #[must_use]
    pub fn table(&self) -> String {
        let mut out = String::from(
            "batch\titem\tgeometry\tstage\tclip\temissive\ttriangles\tundyed\tdiffuse\torigin\tbbox_min\tbbox_max\n",
        );
        for (index, batch) in self.batches.iter().enumerate() {
            out.push_str(&format!(
                "{index}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.3},{:.3},{:.3}\t{:.3},{:.3},{:.3}\n",
                batch.item,
                batch.geometry,
                batch.stage,
                batch.emissive,
                if batch.emissive { "sheet" } else { "-" },
                batch.triangles,
                batch.undyed,
                batch.diffuse,
                batch.origin,
                batch.low[0], batch.low[1], batch.low[2],
                batch.high[0], batch.high[1], batch.high[2],
            ));
        }
        out
    }

    /// Seconds the clip has been played when it is sampled at `time`.
    #[must_use]
    pub fn clip_time(&self) -> Option<f32> {
        self.clip.as_ref().map(|clip| clip.duration())
    }

    /// CPU time of the last pose evaluation, in microseconds.
    #[must_use]
    pub fn pose_micros(&self) -> f32 {
        self.pose_micros.get()
    }
}

impl GpuScene {
    /// Whether something moves on its own: a dye whose program is running.
    #[must_use]
    pub fn animated(&self) -> bool {
        self.animations.is_some() && self.batches.iter().any(|batch| batch.animated)
    }
}

/// What an uploaded view stands for: an image, or a one-pixel stand-in.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum TextureKey {
    /// The address of the `Arc<Image>` the view was uploaded from.
    Image {
        image: usize,
        srgb: bool,
    },
    Fallback {
        rgba: [u8; 4],
        srgb: bool,
    },
}

pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    ids: wgpu::RenderPipeline,
    normals: wgpu::RenderPipeline,
    decal: wgpu::RenderPipeline,
    transparent: wgpu::RenderPipeline,
    emissive: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    camera_buffer: wgpu::Buffer,
    bones_buffer: wgpu::Buffer,
    sampler: wgpu::Sampler,
    /// One view per image, shared by every batch that names it.
    views: RefCell<HashMap<TextureKey, wgpu::TextureView>>,
    uploads: Cell<usize>,
    /// Transparent batches, reordered back to front each frame.
    order: RefCell<Vec<u32>>,
    /// The device has the timestamp features.
    timestamps: bool,
    /// The game materials' layout and pipelines.
    game: GameLayout,
    /// The game materials' frame bindings: the occlusion map.
    game_frame: RefCell<wgpu::BindGroup>,
    /// Reused staging for the game constants.
    game_constants: RefCell<Vec<[f32; 4]>>,
    /// Reused vertex staging for the weapon's per-frame transform.
    scratch: RefCell<Vec<Vertex>>,
    /// The grip frame the weapon buffers were last written for.
    mounted: Cell<Option<[[f32; 4]; 4]>>,
    /// Screen-space ambient occlusion, and whether this run uses it.
    ssao: Ssao,
    ssao_on: bool,
    self_shadow: bool,
    /// Frame-wide bindings: shadow map, comparison sampler, occlusion.
    shared: wgpu::BindGroup,
    shared_layout: wgpu::BindGroupLayout,
    /// Probe, floor and backdrop around the scene.
    studio: Studio,
}

fn make_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    width: u32,
    height: u32,
    rgba: &[u8],
    srgb: bool,
) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let format = if srgb {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// The gear pipeline with the state one queue needs: opaque writes depth and
/// replaces, decals equal-test it, blended queues leave it alone.
fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    blend: wgpu::BlendState,
    compare: wgpu::CompareFunction,
    depth_write: bool,
) -> wgpu::RenderPipeline {
    with_fragment(
        device,
        layout,
        shader,
        format,
        blend,
        compare,
        depth_write,
        "fs",
    )
}

#[allow(clippy::too_many_arguments)]
fn with_fragment(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    blend: wgpu::BlendState,
    compare: wgpu::CompareFunction,
    depth_write: bool,
    fragment: &str,
) -> wgpu::RenderPipeline {
    const ATTRIBUTES: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
        2 => Float32x4,
        3 => Float32x2,
        4 => Float32x2,
        5 => Float32,
        6 => Uint16x4,
        7 => Float32x4,
    ];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fragment),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: ATTRIBUTES,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(depth_write),
            depth_compare: Some(compare),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

pub fn create_depth(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    depth_view(device, width, height)
}

impl Renderer {
    #[allow(clippy::too_many_arguments, reason = "the pipeline set is flat")]
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        studio: bool,
        self_shadow: bool,
        ssao_on: bool,
        size: [u32; 2],
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gear"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let uniform_entry =
            |binding: u32, visibility: wgpu::ShaderStages| wgpu::BindGroupLayoutEntry {
                binding,
                visibility,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            };
        let texture_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler_entry = wgpu::BindGroupLayoutEntry {
            binding: 2,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let mut entries = Vec::with_capacity(13);
        entries.push(uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT));
        entries.push(uniform_entry(1, wgpu::ShaderStages::FRAGMENT));
        entries.push(sampler_entry);
        for binding in 3..=13 {
            entries.push(texture_entry(binding));
        }
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: 14,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::Cube,
                multisampled: false,
            },
            count: None,
        });
        entries.push(uniform_entry(15, wgpu::ShaderStages::FRAGMENT));
        entries.push(uniform_entry(16, wgpu::ShaderStages::VERTEX));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gear"),
            entries: &entries,
        });
        let shared_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gear"),
            bind_group_layouts: &[Some(&layout), Some(&shared_layout)],
            immediate_size: 0,
        });
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bones_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bones"),
            size: size_of::<BonesUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(
            &bones_buffer,
            0,
            bytemuck::bytes_of(&BonesUniform {
                matrices: [[[0.0; 4]; 4]; MAX_BONES],
                count: [0; 4],
            }),
        );
        let opaque = pipeline(
            &device,
            &pipeline_layout,
            &shader,
            format,
            wgpu::BlendState::REPLACE,
            wgpu::CompareFunction::Less,
            true,
        );
        // Decals sit on the plate they decorate: equal depth passes, and
        // blended so the plate shows through.
        let decal = pipeline(
            &device,
            &pipeline_layout,
            &shader,
            format,
            wgpu::BlendState::ALPHA_BLENDING,
            wgpu::CompareFunction::LessEqual,
            false,
        );
        // Hologram sheets: tested, never written, blended.
        let transparent = pipeline(
            &device,
            &pipeline_layout,
            &shader,
            format,
            wgpu::BlendState::ALPHA_BLENDING,
            wgpu::CompareFunction::Less,
            false,
        );
        // The audit's id map: every batch flat in its own colour.
        let ids = with_fragment(
            &device,
            &pipeline_layout,
            &shader,
            format,
            wgpu::BlendState::REPLACE,
            wgpu::CompareFunction::Less,
            true,
            "fs_id",
        );
        let normals = with_fragment(
            &device,
            &pipeline_layout,
            &shader,
            format,
            wgpu::BlendState::REPLACE,
            wgpu::CompareFunction::Less,
            true,
            "fs_normal",
        );
        // Stage-7 glow cards: premultiplied and added, as the web's emissive
        // material (three-d's ADD ignores alpha, hence the premultiply).
        let emissive = pipeline(
            &device,
            &pipeline_layout,
            &shader,
            format,
            wgpu::BlendState::ADDITIVE,
            wgpu::CompareFunction::Less,
            false,
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("gear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            // The environment probe's chain reads its mips through this one.
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let device_features = device.features().contains(
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS,
        );
        let studio = Studio::new(
            &device,
            &queue,
            format,
            studio,
            &camera_buffer,
            &bones_buffer,
        );
        let game = GameLayout::new(&device, format, &shared_layout);
        let mut ssao = Ssao::new(&device, &layout, format);
        if ssao_on {
            ssao.resize(&device, &queue, size);
        }
        let game_frame_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("game frame"),
            layout: &game.group1,
            entries: &[wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(ssao.occlusion()),
            }],
        });
        let shared = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame"),
            layout: &shared_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(studio.shadow()),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(studio.comparison()),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(ssao.occlusion()),
                },
            ],
        });
        Self {
            device,
            queue,
            pipeline: opaque,
            ids,
            normals,
            decal,
            transparent,
            emissive,
            layout,
            camera_buffer,
            bones_buffer,
            sampler,
            views: RefCell::new(HashMap::new()),
            uploads: Cell::new(0),
            order: RefCell::new(Vec::new()),
            timestamps: device_features,
            game,
            game_frame: RefCell::new(game_frame_bind),
            game_constants: RefCell::new(Vec::new()),
            scratch: RefCell::new(Vec::new()),
            mounted: Cell::new(None),
            ssao,
            ssao_on,
            self_shadow,
            shared,
            shared_layout,
            studio,
        }
    }

    /// The viewport changed: the occlusion targets are the target's size, and both bindings that read them follow.
    pub fn resize(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, size: [u32; 2]) {
        if self.ssao_on {
            self.ssao.resize(device, queue, size);
        }
        *self.game_frame.borrow_mut() = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("game frame"),
            layout: &self.game.group1,
            entries: &[wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(self.ssao.occlusion()),
            }],
        });
        self.shared = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame"),
            layout: &self.shared_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(self.studio.shadow()),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(self.studio.comparison()),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(self.ssao.occlusion()),
                },
            ],
        });
    }

    /// The view of an image, uploaded the first time and shared by every
    /// batch that names the same `Arc`.
    fn view(
        &self,
        label: &str,
        image: Option<&Arc<Image>>,
        fallback: [u8; 4],
        srgb: bool,
    ) -> wgpu::TextureView {
        let usable = image.is_some_and(|image| {
            image.width > 0
                && image.height > 0
                && image.rgba.len() == image.width as usize * image.height as usize * 4
        });
        let key = match image {
            Some(image) if usable => TextureKey::Image {
                image: Arc::as_ptr(image) as usize,
                srgb,
            },
            _ => TextureKey::Fallback {
                rgba: fallback,
                srgb,
            },
        };
        if let Some(view) = self.views.borrow().get(&key) {
            return view.clone();
        }
        let view = match image {
            Some(image) if usable => make_view(
                &self.device,
                &self.queue,
                label,
                image.width,
                image.height,
                &image.rgba,
                srgb,
            ),
            _ => make_view(&self.device, &self.queue, label, 1, 1, &fallback, srgb),
        };
        self.uploads.set(self.uploads.get() + 1);
        self.views.borrow_mut().insert(key, view.clone());
        view
    }

    fn textures(&self, material: &Material, lookup: Option<&Arc<Image>>) -> Vec<wgpu::TextureView> {
        vec![
            self.view("diffuse", material.diffuse.as_ref(), WHITE, true),
            self.view("normal", material.normal.as_ref(), FLAT_NORMAL, false),
            self.view("gearstack", material.gearstack.as_ref(), GRAY, false),
            self.view("dyeslot", material.dyeslot.as_ref(), NO_DYE_SLOT, false),
            self.view(
                "armor diffuse",
                material.details[0].diffuse.as_ref(),
                WHITE,
                true,
            ),
            self.view(
                "armor normal",
                material.details[0].normal.as_ref(),
                FLAT_NORMAL,
                false,
            ),
            self.view(
                "cloth diffuse",
                material.details[1].diffuse.as_ref(),
                WHITE,
                true,
            ),
            self.view(
                "cloth normal",
                material.details[1].normal.as_ref(),
                FLAT_NORMAL,
                false,
            ),
            self.view(
                "suit diffuse",
                material.details[2].diffuse.as_ref(),
                WHITE,
                true,
            ),
            self.view(
                "suit normal",
                material.details[2].normal.as_ref(),
                FLAT_NORMAL,
                false,
            ),
            self.view("iridescence", lookup, WHITE, false),
        ]
    }

    /// Drops the uploaded images. Required before uploading another scene: the cache is keyed by the images' addresses, which a new scene may reuse.
    pub fn forget_textures(&mut self) {
        self.views.get_mut().clear();
    }

    pub fn upload(&mut self, scene: &Scene) -> GpuScene {
        let mut batches = Vec::with_capacity(scene.batches.len());
        let mut missing_diffuse = 0usize;
        for (index, batch) in scene.batches.iter().enumerate() {
            let material = &batch.material;
            let lookup = scene.iridescence.as_ref().map(|(image, _)| image);
            let textures = self.textures(material, lookup);
            let game = batch.game.as_ref().and_then(|effect| {
                let draw = self.game_draw(effect, &textures);
                match &draw {
                    Some(_) => detail!(
                        "game material: {} on {} triangles (program {})",
                        batch.item,
                        batch.vertices.len() / 3,
                        effect.shader
                    ),
                    None => detail!(
                        "game material: {} fell back to the gear material (program {})",
                        batch.item,
                        effect.shader
                    ),
                }
                draw
            });
            // x: sample gearstack, y: clip threshold, z: glow, w: blend
            // (the fragment shader writes the sampled alpha out).
            let flags = match batch.stage {
                Stage::Opaque => [
                    f32::from(batch.alpha_clip),
                    0.5,
                    f32::from(!batch.alpha_clip && !material.undyed),
                    0.0,
                ],
                Stage::Decal => [1.0, 0.0, 0.0, 1.0],
                Stage::Transparent => [1.0, 0.0, 1.0, 1.0],
            };
            let emissive = f32::from(batch.emissive);
            let iridescence_rows = scene.iridescence.as_ref().map_or([0; 4], |(_, rows)| *rows);
            let iridescence = f32::from(
                scene.iridescence.is_some()
                    && !material.undyed
                    && batch.stage != Stage::Transparent,
            );
            let uniform = MaterialUniform {
                layers: material.layers.map(DyeLayerUniform::from),
                flags,
                iridescence_rows,
                options: [
                    iridescence,
                    f32::from(material.undyed),
                    emissive,
                    f32::from(batch.stage == Stage::Opaque),
                ],
                debug_id: [index as f32, 0.0, 0.0, 0.0],
            };
            let material_buffer =
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("material"),
                        contents: bytemuck::bytes_of(&uniform),
                        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    });
            let mut entries = vec![
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: material_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ];
            entries.extend(
                textures
                    .iter()
                    .enumerate()
                    .map(|(i, view)| wgpu::BindGroupEntry {
                        binding: 3 + u32::try_from(i).expect("few textures"),
                        resource: wgpu::BindingResource::TextureView(view),
                    }),
            );
            let (probe, rig) = self.studio.bindings();
            entries.push(wgpu::BindGroupEntry {
                binding: 14,
                resource: wgpu::BindingResource::TextureView(probe),
            });
            entries.push(wgpu::BindGroupEntry {
                binding: 15,
                resource: rig.as_entire_binding(),
            });
            entries.push(wgpu::BindGroupEntry {
                binding: 16,
                resource: self.bones_buffer.as_entire_binding(),
            });
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("batch"),
                layout: &self.layout,
                entries: &entries,
            });
            let vertices = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("vertices"),
                    contents: bytemuck::cast_slice(&batch.vertices),
                    usage: wgpu::BufferUsages::VERTEX
                        | if batch.weapon {
                            wgpu::BufferUsages::COPY_DST
                        } else {
                            wgpu::BufferUsages::empty()
                        },
                });
            let mut low = [f32::INFINITY; 3];
            let mut high = [f32::NEG_INFINITY; 3];
            for vertex in &batch.vertices {
                for axis in 0..3 {
                    low[axis] = low[axis].min(vertex.position[axis]);
                    high[axis] = high[axis].max(vertex.position[axis]);
                }
            }
            let centre = [0, 1, 2].map(|axis| (low[axis] + high[axis]) * 0.5);
            let animations = scene.animations.as_deref();
            let animated = animations.is_some_and(|animations| {
                material
                    .dyes
                    .iter()
                    .flatten()
                    .any(|(hash, _)| animations.get(*hash).is_some())
            });
            let diffuse = material
                .diffuse
                .as_ref()
                .map(|image| format!("{}x{}", image.width, image.height));
            let diffuse_label = diffuse.clone().unwrap_or_else(|| "fallback".to_owned());
            if diffuse.is_none() {
                missing_diffuse += 1;
            }
            detail!(
                "batch {index}: {:?}, {} vertices, undyed {}, animated {}, diffuse {:?}",
                batch.stage,
                batch.vertices.len(),
                material.undyed,
                animated,
                diffuse
            );
            batches.push(GpuBatch {
                vertices,
                vertex_count: batch.vertices.len() as u32,
                bind_group,
                stage: batch.stage,
                emissive: batch.emissive,
                positions: batch.vertices.clone(),
                item: batch.item.clone(),
                geometry: batch.geometry,
                origin: batch.origin.label(),
                triangles: u32::try_from(batch.vertices.len() / 3).expect("few triangles"),
                low,
                high,
                diffuse: diffuse_label.clone(),
                undyed: material.undyed,
                centre,
                material: batch.material.clone(),
                uniform,
                animated,
                material_buffer,
                game,
                _textures: textures,
            });
        }
        detail!(
            "textures: {} uploaded for {} batches, {missing_diffuse} with the white diffuse fallback",
            self.uploads.get(),
            batches.len()
        );
        self.studio
            .prepare(&self.device, &self.queue, scene, &batches);
        let grip_rest = scene.skeleton.as_ref().and_then(|skeleton| {
            let bone = skeleton.bones.get(skeleton.index("b_r_grip")?)?;
            Some(rest_frame(bone.translation, bone.rotation))
        });
        GpuScene {
            batches,
            animations: scene.animations.clone(),
            skeleton: scene.skeleton.clone(),
            clip: scene.clip.clone(),
            pose: scene.pose.clone(),
            pose_bones: Cell::new(None),
            pose_micros: Cell::new(0.0),
            reported: Cell::new(false),
            weapon: scene.weapon.clone(),
            grip_rest,
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "a frame's knobs, as the renderer takes them"
    )]
    pub fn render(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        size: [u32; 2],
        scene: &GpuScene,
        camera: &Camera,
        time: f32,
        only: Option<usize>,
        queries: Option<&wgpu::QuerySet>,
    ) {
        self.render_with(
            encoder,
            target,
            depth,
            size,
            scene,
            camera,
            time,
            only,
            queries,
            Map::Off,
        );
    }

    /// Poses the weapon: its base vertices through the grip's world frame,
    /// rewritten in place, so the shadow, occlusion and gear passes all
    /// read the same buffers.
    fn mount_weapon(&self, scene: &GpuScene, grip: &[[f32; 4]; 4]) {
        let mut scratch = self.scratch.borrow_mut();
        for &index in &scene.weapon {
            let Some(batch) = scene.batches.get(index) else {
                continue;
            };
            scratch.clear();
            scratch.extend(batch.positions.iter().map(|vertex| {
                let mut posed = *vertex;
                posed.position = transform_point(grip, vertex.position);
                posed.normal = normalize(transform_direction(grip, vertex.normal));
                let tangent = transform_direction(
                    grip,
                    [vertex.tangent[0], vertex.tangent[1], vertex.tangent[2]],
                );
                posed.tangent = [tangent[0], tangent[1], tangent[2], vertex.tangent[3]];
                posed
            }));
            self.queue
                .write_buffer(&batch.vertices, 0, bytemuck::cast_slice(&scratch));
        }
    }

    /// The weapon's posed bbox and the grip it rides, for the mount check.
    fn report_weapon(&self, scene: &GpuScene, grip: &[[f32; 4]; 4]) {
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        let mut nearest = f32::INFINITY;
        let origin = [grip[3][0], grip[3][1], grip[3][2]];
        for &index in &scene.weapon {
            for vertex in &scene.batches[index].positions {
                let point = transform_point(grip, vertex.position);
                for axis in 0..3 {
                    low[axis] = low[axis].min(point[axis]);
                    high[axis] = high[axis].max(point[axis]);
                }
                let offset = [0, 1, 2].map(|axis| (point[axis] - origin[axis]).powi(2));
                nearest = nearest.min(offset[0] + offset[1] + offset[2]);
            }
        }
        detail!(
            "weapon: grip origin {origin:?}, bbox {low:?}..{high:?}, nearest vertex {:.4} m from the bone",
            nearest.sqrt()
        );
    }

    /// The same frame, every batch flat in its own colour, nothing else:
    /// the audit's batch id map.
    pub fn id_map(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        size: [u32; 2],
        scene: &GpuScene,
        camera: &Camera,
        time: f32,
    ) {
        self.render_with(
            encoder,
            target,
            depth,
            size,
            scene,
            camera,
            time,
            None,
            None,
            Map::Ids,
        );
    }

    /// World normals as colour: a flat card is one colour, a shell a gradient.
    pub fn normal_map(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        size: [u32; 2],
        scene: &GpuScene,
        camera: &Camera,
        time: f32,
    ) {
        self.render_with(
            encoder,
            target,
            depth,
            size,
            scene,
            camera,
            time,
            None,
            None,
            Map::Normals,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn render_with(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        size: [u32; 2],
        scene: &GpuScene,
        camera: &Camera,
        time: f32,
        only: Option<usize>,
        queries: Option<&wgpu::QuerySet>,
        map: Map,
    ) {
        if map != Map::Off {
            let aspect = size[0] as f32 / size[1].max(1) as f32;
            let eye = camera.eye();
            let uniform = CameraUniform {
                view_proj: camera.view_proj(aspect),
                eye: [eye[0], eye[1], eye[2], 1.0],
            };
            self.queue
                .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
            // The pose, so the id map matches what is on screen.
            if let Some(bones) = scene.uniforms(time) {
                self.queue
                    .write_buffer(&self.bones_buffer, 0, bytemuck::bytes_of(&bones));
            }
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("id map"),
                multiview_mask: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(if map == Map::Ids {
                &self.ids
            } else {
                &self.normals
            });
            pass.set_bind_group(1, &self.shared, &[]);
            for batch in &scene.batches {
                pass.set_bind_group(0, &batch.bind_group, &[]);
                pass.set_vertex_buffer(0, batch.vertices.slice(..));
                pass.draw(0..batch.vertex_count, 0..1);
            }
            return;
        }
        let aspect = size[0] as f32 / size[1].max(1) as f32;
        let eye = camera.eye();
        let uniform = CameraUniform {
            view_proj: camera.view_proj(aspect),
            eye: [eye[0], eye[1], eye[2], 1.0],
        };
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
        self.studio
            .update(&self.queue, camera, aspect, self.self_shadow, self.ssao_on);
        if !scene.weapon.is_empty()
            && let Some(grip) = scene.grip(time)
        {
            if self.mounted.get() != Some(grip) {
                self.mounted.set(Some(grip));
                self.mount_weapon(scene, &grip);
                self.report_weapon(scene, &grip);
            }
        }
        if let Some(queries) = queries {
            encoder.write_timestamp(queries, 0);
        }
        if self.ssao_on {
            self.ssao.write(&self.queue, camera, aspect);
            self.ssao.draw_depth(encoder, &scene.batches);
        }
        if let Some(queries) = queries {
            encoder.write_timestamp(queries, 1);
        }
        if self.ssao_on {
            self.ssao.draw(encoder);
        }
        if let Some(queries) = queries {
            encoder.write_timestamp(queries, 2);
        }
        // The bones: the clip's locals at this time, or the static pose's
        // matrices (walked once). Uploading 72 matrices is all a frame costs
        // on the CPU.
        if let Some(uniform) = scene.uniforms(time) {
            let started = std::time::Instant::now();
            // Once: what the pose costs on the CPU and what it covers, so a
            // broken skin (an exploded vertex, a zero weight) is visible.
            if !scene.reported.get()
                && let (Some(skeleton), Some(clip)) = (&scene.skeleton, &scene.clip)
            {
                scene.reported.set(true);
                let started = std::time::Instant::now();
                for _ in 0..20 {
                    let locals = clip.at(time);
                    let rig = viewer::Rig::animated(skeleton, &locals);
                    std::hint::black_box(rig.matrices());
                }
                let mut bind_low = [f32::INFINITY; 3];
                let mut bind_high = [f32::NEG_INFINITY; 3];
                let mut posed_low = [f32::INFINITY; 3];
                let mut posed_high = [f32::NEG_INFINITY; 3];
                for batch in &scene.batches {
                    for vertex in &batch.positions {
                        let skin = &uniform.matrices;
                        let mut skinned = [0.0f32; 3];
                        let mut total = 0.0f32;
                        for i in 0..4 {
                            let weight = vertex.weights[i];
                            if weight <= 0.0 {
                                continue;
                            }
                            total += weight;
                            let bone = usize::from(vertex.bones[i].min(MAX_BONES as u16 - 1));
                            let matrix = skin[bone];
                            for axis in 0..3 {
                                skinned[axis] += weight
                                    * (matrix[0][axis] * vertex.position[0]
                                        + matrix[1][axis] * vertex.position[1]
                                        + matrix[2][axis] * vertex.position[2]
                                        + matrix[3][axis]);
                            }
                        }
                        let point = if total > 0.0 {
                            skinned
                        } else {
                            vertex.position
                        };
                        for axis in 0..3 {
                            bind_low[axis] = bind_low[axis].min(vertex.position[axis]);
                            bind_high[axis] = bind_high[axis].max(vertex.position[axis]);
                            posed_low[axis] = posed_low[axis].min(point[axis]);
                            posed_high[axis] = posed_high[axis].max(point[axis]);
                        }
                    }
                }
                detail!(
                    "pose: {:.1} µs cpu (20 runs {:.1} µs), bind {bind_low:?}..{bind_high:?}, posed {posed_low:?}..{posed_high:?}",
                    started.elapsed().as_secs_f32() * 1e6 / 20.0,
                    started.elapsed().as_secs_f32() * 1e6,
                );
            }
            self.queue
                .write_buffer(&self.bones_buffer, 0, bytemuck::bytes_of(&uniform));
            scene.pose_micros.set(started.elapsed().as_secs_f32() * 1e6);
            // The key light's shadow follows the pose: redraw its map first,
            // in its own encoder so the main pass stays one submission.
            let mut shadow = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("shadow"),
                });
            self.studio.draw_shadow(&mut shadow, &scene.batches);
            self.queue.submit(Some(shadow.finish()));
        }
        self.write_game_constants(scene, time, camera);
        // The animated dyes' programs rewrite the layers at this time; the
        // batches whose dyes never move keep the frozen frame.
        if let Some(animations) = &scene.animations {
            for batch in scene.batches.iter().filter(|batch| batch.animated) {
                let mut uniform = batch.uniform;
                uniform.layers = batch
                    .material
                    .layers_at(Some(animations), time)
                    .map(Into::into);
                self.queue
                    .write_buffer(&batch.material_buffer, 0, bytemuck::bytes_of(&uniform));
            }
        }

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.045,
                        g: 0.05,
                        b: 0.06,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        // The vignette first: everything else draws over it.
        if only.is_none() {
            self.studio.draw_backdrop(&mut pass);
        }
        // Opaque queue: plates and cut-out parts, depth written.
        pass.set_bind_group(1, &self.shared, &[]);
        pass.set_pipeline(&self.pipeline);
        for (index, batch) in scene.batches.iter().enumerate() {
            if batch.stage != Stage::Opaque || only.is_some_and(|only| only != index) {
                continue;
            }
            match &batch.game {
                Some(game) => {
                    pass.set_pipeline(&game.pipeline);
                    pass.set_bind_group(0, &game.bind, &[]);
                    pass.set_bind_group(1, &*self.game_frame.borrow(), &[]);
                    pass.set_vertex_buffer(0, batch.vertices.slice(..));
                    pass.draw(0..batch.vertex_count, 0..1);
                    // The next batch is drawn by the gear pipeline again.
                    pass.set_pipeline(&self.pipeline);
                    pass.set_bind_group(1, &self.shared, &[]);
                }
                None => draw(&mut pass, batch),
            }
        }
        // Decals over the plate they decorate: equal depth, no write.
        pass.set_pipeline(&self.decal);
        for (index, batch) in scene.batches.iter().enumerate() {
            if batch.stage != Stage::Decal || only.is_some_and(|only| only != index) {
                continue;
            }
            draw(&mut pass, batch);
        }
        // The floor catches the key light's shadow; glows draw over it.
        if only.is_none() {
            self.studio.draw_floor(&mut pass);
        }
        // Hologram sheets and glow cards, farthest batch first so overlaps
        // layer the way they would without depth writes.
        pass.set_pipeline(&self.transparent);
        let mut order = self.order.borrow_mut();
        order.clear();
        order.extend(
            scene
                .batches
                .iter()
                .enumerate()
                .filter(|(_, batch)| match batch.stage {
                    Stage::Transparent => true,
                    Stage::Decal | Stage::Opaque => false,
                })
                .map(|(index, _)| index as u32),
        );
        let distance = |batch: &GpuBatch| {
            let centre = batch.centre;
            (centre[0] - eye[0]).powi(2)
                + (centre[1] - eye[1]).powi(2)
                + (centre[2] - eye[2]).powi(2)
        };
        order.sort_by(|&near, &far| {
            distance(&scene.batches[far as usize])
                .total_cmp(&distance(&scene.batches[near as usize]))
        });
        for &index in order.iter() {
            if only.is_some_and(|only| only != index as usize) {
                continue;
            }
            let batch = &scene.batches[index as usize];
            pass.set_pipeline(if batch.emissive {
                &self.emissive
            } else {
                &self.transparent
            });
            draw(&mut pass, batch);
        }
    }
}

fn draw(pass: &mut wgpu::RenderPass<'_>, batch: &GpuBatch) {
    pass.set_bind_group(0, &batch.bind_group, &[]);
    pass.set_vertex_buffer(0, batch.vertices.slice(..));
    pass.draw(0..batch.vertex_count, 0..1);
}

/// The clip's bone matrices at `time`, in the layout the shader reads.
fn pose_uniform(skeleton: &tgx::Skeleton, clip: &tgx::Clip, time: f32) -> BonesUniform {
    let locals = clip.at(time);
    let rig = viewer::Rig::animated(skeleton, &locals);
    rig_uniform(&rig)
}

/// A rig's matrices in the layout the shader reads.
fn rig_uniform(rig: &viewer::Rig) -> BonesUniform {
    let mut uniform = BonesUniform {
        matrices: [[[0.0; 4]; 4]; MAX_BONES],
        count: [0; 4],
    };
    let count = rig.matrices().len().min(MAX_BONES);
    for (index, matrix) in rig.matrices().iter().take(count).enumerate() {
        uniform.matrices[index] = [
            matrix.x.into(),
            matrix.y.into(),
            matrix.z.into(),
            matrix.w.into(),
        ];
    }
    uniform.count[0] = u32::try_from(count).expect("few bones");
    uniform
}

impl GpuScene {
    /// Drop the clip: the same batches drawn in the bind pose.
    fn bind_pose(&mut self) -> Option<Arc<tgx::Clip>> {
        self.clip.take()
    }
}

impl GameLayout {
    /// The bindings `game_host.glsl` and its programs declare.
    fn new(
        device: &wgpu::Device,
        _format: wgpu::TextureFormat,
        shared: &wgpu::BindGroupLayout,
    ) -> Self {
        let uniform = |binding: u32, visibility: wgpu::ShaderStages| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let texture = |binding: u32, visibility: wgpu::ShaderStages| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let vertex = wgpu::ShaderStages::VERTEX;
        let mut entries = vec![
            uniform(0, fragment),
            uniform(1, fragment),
            uniform(2, fragment),
            uniform(3, fragment),
            wgpu::BindGroupLayoutEntry {
                binding: 30,
                visibility: fragment,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            uniform(40, fragment),
            uniform(41, vertex),
            uniform(42, vertex),
            uniform(43, fragment),
        ];
        for binding in 10..20 {
            entries.push(texture(binding, fragment));
        }
        for binding in 110..114 {
            entries.push(texture(binding, fragment));
        }
        let group0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("game material"),
            entries: &entries,
        });
        // The occlusion map: group 1, as the gear's shared group binds it.
        let group1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("game frame"),
            entries: &[texture(2, fragment)],
        });
        let _ = shared;
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("game material"),
            bind_group_layouts: &[Some(&group0), Some(&group1)],
            immediate_size: 0,
        });
        Self {
            group0,
            group1,
            layout,
            pipelines: RefCell::new(HashMap::new()),
        }
    }

    /// The pipeline of the table's program `index`: the game's own pixel
    /// shader (translated here) over the gear's vertex stage.
    fn pipeline(
        &self,
        device: &wgpu::Device,
        index: usize,
        table: &tgx::EffectTable,
        format: wgpu::TextureFormat,
    ) -> Result<Arc<wgpu::RenderPipeline>, String> {
        if let Some(pipeline) = self.pipelines.borrow().get(&index) {
            return Ok(pipeline.clone());
        }
        let wgsl = crate::game::translate(table, index)?;
        let vertex = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("game vs"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("bones.wgsl"),
                    "\n",
                    include_str!("shaders/game_vs.wgsl")
                )
                .into(),
            ),
        });
        let fragment = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("game ps"),
            source: wgpu::ShaderSource::Wgsl(wgsl.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("game"),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &vertex,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x3,
                        2 => Float32x4,
                        3 => Float32x2,
                        4 => Float32x2,
                        5 => Float32,
                        6 => Uint16x4,
                        7 => Float32x4,
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &fragment,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let pipeline = Arc::new(pipeline);
        self.pipelines.borrow_mut().insert(index, pipeline.clone());
        Ok(pipeline)
    }
}

impl Renderer {
    /// The game material of a batch: its program's pipeline (compiled on
    /// first use), its constant buffers, and the plates, detail and own
    /// textures the program reads.
    fn game_draw(
        &self,
        effect: &crate::item::GameEffect,
        textures: &[wgpu::TextureView],
    ) -> Option<GameDraw> {
        let pipeline = match self.game.pipeline(
            &self.device,
            effect.shader,
            &effect.table,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ) {
            Ok(pipeline) => pipeline,
            Err(error) => {
                detail!("game material: {error}");
                return None;
            }
        };
        let uniform = |label: &str, size: u64| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        // The game's constant buffers: 35 rows of material constants, 63 of
        // dyes, 14 of view and 2 of frame, each sized with room to spare.
        let cb0 = uniform("game cb0", 64 * 16);
        let cb7 = uniform("game cb7", 64 * 16);
        let cb12 = uniform("game cb12", 64 * 16);
        let cb13 = uniform("game cb13", 64 * 16);
        let flags = uniform("game flags", 16);
        self.queue.write_buffer(
            &flags,
            0,
            bytemuck::cast_slice(&[[effect.srgb as f32, 0.0, 0.0, 0.0]]),
        );
        // The frame constants: the game's exposure of emission (row 1).
        let mut frame = [[0.0f32; 4]; 2];
        frame[1] = [4.0, 0.0, 0.0, 1.0];
        self.queue
            .write_buffer(&cb13, 0, bytemuck::cast_slice(&frame));
        let black = make_view(
            &self.device,
            &self.queue,
            "game black",
            1,
            1,
            &[0, 0, 0, 255],
            false,
        );
        let mut own: Vec<wgpu::TextureView> = Vec::new();
        for register in [10u8, 11, 12, 13] {
            let found = effect.textures.iter().find(|(known, _)| *known == register);
            own.push(found.map_or_else(
                || black.clone(),
                |(_, image)| self.view("game own", Some(image), [0, 0, 0, 255], true),
            ));
        }
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: cb0.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: cb7.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: cb12.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: cb13.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 30,
                resource: wgpu::BindingResource::Sampler(&self.sampler),
            },
            wgpu::BindGroupEntry {
                binding: 40,
                resource: self.studio.uniform().as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 41,
                resource: self.camera_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 42,
                resource: self.bones_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 43,
                resource: flags.as_entire_binding(),
            },
        ];
        for (index, texture) in textures.iter().take(10).enumerate() {
            entries.push(wgpu::BindGroupEntry {
                binding: 10 + u32::try_from(index).expect("few plates"),
                resource: wgpu::BindingResource::TextureView(texture),
            });
        }
        for (index, texture) in own.iter().enumerate() {
            entries.push(wgpu::BindGroupEntry {
                binding: 110 + u32::try_from(index).expect("few textures"),
                resource: wgpu::BindingResource::TextureView(texture),
            });
        }
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("game material"),
            layout: &self.game.group0,
            entries: &entries,
        });
        Some(GameDraw {
            pipeline,
            bind,
            cb0,
            cb7,
            cb12,
            effect: effect.effect.clone(),
            table: effect.table.clone(),
        })
    }
}

impl Renderer {
    /// The game constants of every game batch at `time`: the effect's own
    /// (cb0), the dyes' (cb7) and the view's (cb12); the frame's exposure
    /// rides the studio's uniform.
    fn write_game_constants(&self, scene: &GpuScene, time: f32, camera: &Camera) {
        if !scene.batches.iter().any(|batch| batch.game.is_some()) {
            return;
        }
        let eye = camera.eye();
        let mut view = [[0.0f32; 4]; 14];
        // Bungie's axes (Z up) of the viewer's camera, as `viewer::game`.
        view[7] = [eye[2], eye[0], eye[1], 1.0];
        let mut constants = self.game_constants.borrow_mut();
        for batch in &scene.batches {
            let Some(game) = &batch.game else {
                continue;
            };
            game.effect.constants(time, |_| false, &mut constants);
            self.queue
                .write_buffer(&game.cb0, 0, bytemuck::cast_slice(&constants));
            let mut properties = batch.material.dyes.clone().map(|dye| {
                dye.map(|(hash, mut properties)| {
                    if let Some(program) = scene
                        .animations
                        .as_deref()
                        .and_then(|animations| animations.get(hash))
                    {
                        program.run(time, &mut properties);
                    }
                    (hash, properties)
                })
            });
            let dyes = tgx::dye_constants(std::array::from_fn(|channel| {
                let (hash, properties) = properties[channel].as_ref()?;
                Some((properties, game.table.detail_normal_remap(*hash)))
            }));
            properties = [None, None, None];
            self.queue
                .write_buffer(&game.cb7, 0, bytemuck::cast_slice(&dyes));
            self.queue
                .write_buffer(&game.cb12, 0, bytemuck::cast_slice(&view));
        }
    }
}

/// The audit's id map: every batch flat in its own colour, bind and at
/// `time`, so a region of the frame can be traced to a batch by pixel.
pub fn debug_ids(
    scene: &Scene,
    camera: &Camera,
    width: u32,
    height: u32,
    time: f32,
    studio: bool,
    self_shadow: bool,
    ssao: bool,
    dir: &str,
) -> Result<(), Box<dyn Error>> {
    let (renderer, mut gpu_scene) = open(scene, studio, self_shadow, ssao, [width, height])?;
    std::fs::create_dir_all(dir)?;
    std::fs::write(format!("{dir}/batches.tsv"), gpu_scene.table())?;
    let clip = gpu_scene.bind_pose();
    let (pixels, _) = frame(
        &renderer,
        &gpu_scene,
        camera,
        width,
        height,
        0.0,
        None,
        false,
        Map::Ids,
    )?;
    save(pixels, width, height, &format!("{dir}/ids-bind.png"))?;
    gpu_scene.clip = clip;
    let (pixels, _) = frame(
        &renderer,
        &gpu_scene,
        camera,
        width,
        height,
        time,
        None,
        false,
        Map::Ids,
    )?;
    save(pixels, width, height, &format!("{dir}/ids-{time:.3}s.png"))?;
    let (pixels, _) = frame(
        &renderer,
        &gpu_scene,
        camera,
        width,
        height,
        time,
        None,
        false,
        Map::Normals,
    )?;
    save(
        pixels,
        width,
        height,
        &format!("{dir}/normals-{time:.3}s.png"),
    )?;
    let clip = gpu_scene.bind_pose();
    let (pixels, _) = frame(
        &renderer,
        &gpu_scene,
        camera,
        width,
        height,
        0.0,
        None,
        false,
        Map::Normals,
    )?;
    save(pixels, width, height, &format!("{dir}/normals-bind.png"))?;
    gpu_scene.clip = clip;
    detail!("id maps written to {dir}");
    Ok(())
}

/// Headless render: no window or surface, one frame into a PNG.
/// Device, queue and renderer for a headless frame.
fn open(
    scene: &Scene,
    studio: bool,
    self_shadow: bool,
    ssao: bool,
    size: [u32; 2],
) -> Result<(Renderer, GpuScene), Box<dyn Error>> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        ..Default::default()
    }))?;
    // Timestamps time the frame on the GPU.
    let wanted = wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    let timestamps = adapter.features().contains(wanted);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("native-poc-snapshot"),
        required_features: if timestamps {
            wanted
        } else {
            wgpu::Features::empty()
        },
        ..Default::default()
    }))?;
    let info = adapter.get_info();
    let _ = ADAPTER.set(format!("{} ({:?})", info.name, info.backend));
    say!("adapter: {} ({:?})", info.name, info.backend);
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut renderer = Renderer::new(device, queue, format, studio, self_shadow, ssao, size);
    let gpu_scene = renderer.upload(scene);
    Ok((renderer, gpu_scene))
}

/// One frame into raw RGBA rows, or only batch `only` with the rest left
/// out (the batch audit). Returns the pixels and, when `timed`, the GPU
/// time of the pass in milliseconds.
fn frame(
    renderer: &Renderer,
    scene: &GpuScene,
    camera: &Camera,
    width: u32,
    height: u32,
    time: f32,
    only: Option<usize>,
    timed: bool,
    map: Map,
) -> Result<(Vec<u8>, Option<LayerRanges>), Box<dyn Error>> {
    let targets = Targets::new(&renderer.device, [width, height]);
    frame_into(renderer, scene, camera, &targets, time, only, timed, map)
}

/// The colour and depth a frame draws into and the buffer it is read back through, kept by a view that draws the same size again.
struct Targets {
    size: [u32; 2],
    color: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth: wgpu::TextureView,
    output: wgpu::Buffer,
    /// Bytes per readback row, padded to the copy alignment.
    padded: u32,
}

impl Targets {
    fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
        let [width, height] = size;
        let color = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("snapshot"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
        let padded = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("snapshot readback"),
            size: u64::from(padded * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            size,
            color,
            color_view,
            depth: depth_view(device, width, height),
            output,
            padded,
        }
    }
}

/// `frame` into `targets`, which are reused as they are.
fn frame_into(
    renderer: &Renderer,
    scene: &GpuScene,
    camera: &Camera,
    targets: &Targets,
    time: f32,
    only: Option<usize>,
    timed: bool,
    map: Map,
) -> Result<(Vec<u8>, Option<LayerRanges>), Box<dyn Error>> {
    let [width, height] = targets.size;
    let (color, color_view, depth, output, padded) = (
        &targets.color,
        &targets.color_view,
        &targets.depth,
        &targets.output,
        targets.padded,
    );
    let queries = (timed && renderer.timestamps).then(|| {
        renderer.device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("frame"),
            ty: wgpu::QueryType::Timestamp,
            count: 4,
        })
    });
    let mut encoder = renderer
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("snapshot"),
        });
    if map != Map::Off {
        if map == Map::Ids {
            renderer.id_map(
                &mut encoder,
                color_view,
                depth,
                [width, height],
                scene,
                camera,
                time,
            );
        } else {
            renderer.normal_map(
                &mut encoder,
                color_view,
                depth,
                [width, height],
                scene,
                camera,
                time,
            );
        }
    } else {
        renderer.render(
            &mut encoder,
            color_view,
            depth,
            [width, height],
            scene,
            camera,
            time,
            only,
            queries.as_ref(),
        );
    }
    // The main pass is over when `render` returns: time its end here.
    if let Some(queries) = &queries {
        encoder.write_timestamp(queries, 3);
    }
    let unpadded = width * 4;
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: color,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: output,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    let timing = queries.as_ref().map(|_| {
        let resolve = renderer.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("timestamps"),
            size: 32,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let staging = renderer.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("timestamps readback"),
            size: 32,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        (resolve, staging)
    });
    if let (Some(queries), Some((resolve, staging))) = (&queries, &timing) {
        encoder.resolve_query_set(queries, 0..4, resolve, 0);
        encoder.copy_buffer_to_buffer(resolve, 0, staging, 0, 32);
    }
    renderer.queue.submit(Some(encoder.finish()));
    let (tx, rx) = std::sync::mpsc::channel();
    output
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
    renderer.device.poll(wgpu::PollType::wait_indefinitely())?;
    rx.recv()??;
    let ms = if let Some((_, staging)) = &timing {
        let (tx, rx) = std::sync::mpsc::channel();
        staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        renderer.device.poll(wgpu::PollType::wait_indefinitely())?;
        rx.recv()??;
        let data = staging.slice(..).get_mapped_range()?;
        let ticks = |at: usize| {
            let mut bytes = [0u8; 8];
            bytes.copy_from_slice(&data[at..at + 8]);
            u64::from_le_bytes(bytes)
        };
        let period = f64::from(renderer.queue.get_timestamp_period()) / 1e6;
        let at = |index: usize| ticks(index * 8) as f64 * period;
        let depth_ms = at(1) - at(0);
        let occlusion_ms = at(2) - at(1);
        let main_ms = at(3) - at(2);
        let total_ms = at(3) - at(0);
        drop(data);
        staging.unmap();
        Some((depth_ms, occlusion_ms, main_ms, total_ms))
    } else {
        None
    };
    let data = output.slice(..).get_mapped_range()?;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        let start = (row * padded) as usize;
        pixels.extend_from_slice(&data[start..start + unpadded as usize]);
    }
    drop(data);
    output.unmap();
    Ok((pixels, ms))
}

fn save(pixels: Vec<u8>, width: u32, height: u32, path: &str) -> Result<(), Box<dyn Error>> {
    let image = image::RgbaImage::from_raw(width, height, pixels).ok_or("bad snapshot size")?;
    image.save(path)?;
    detail!("snapshot written to {path}");
    Ok(())
}

pub fn snapshot(
    scene: &Scene,
    camera: &Camera,
    width: u32,
    height: u32,
    time: f32,
    studio: bool,
    self_shadow: bool,
    ssao: bool,
    path: &str,
) -> Result<(), Box<dyn Error>> {
    let (renderer, gpu_scene) = open(scene, studio, self_shadow, ssao, [width, height])?;
    let (pixels, timing) = frame(
        &renderer,
        &gpu_scene,
        camera,
        width,
        height,
        time,
        None,
        true,
        Map::Off,
    )?;
    if let Some((depth, occlusion, main, total)) = timing {
        detail!(
            "gpu: depth {depth:.3} ms, occlusion {occlusion:.3} ms, main {main:.3} ms, total {total:.3} ms"
        );
    }
    save(pixels, width, height, path)
}

/// The stage the GPUI shell shows: the scene on a device of its own,
/// rendered offscreen at the stage's size and read back as RGBA.
/// The adapter and backend the stages run on, once one has started; the
/// Settings panel's About line.
static ADAPTER: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The GPU the stage opened: "AMD Radeon ... (Vulkan)", or "not
/// initialised" before any stage exists.
#[must_use]
pub fn adapter() -> String {
    ADAPTER
        .get()
        .cloned()
        .unwrap_or_else(|| "not initialised".to_owned())
}

/// The shell's stage: one device for the whole run, the scene on it, and the targets of the last size drawn.
pub struct StageView {
    renderer: Renderer,
    scene: GpuScene,
    targets: Targets,
}

impl StageView {
    /// The scene on a fresh device at `size`.
    ///
    /// # Errors
    /// No adapter or device.
    pub fn new(scene: &Scene, size: [u32; 2]) -> Result<Self, Box<dyn Error>> {
        let (renderer, gpu_scene) = open(scene, true, true, true, size)?;
        let targets = Targets::new(&renderer.device, size);
        Ok(Self {
            renderer,
            scene: gpu_scene,
            targets,
        })
    }

    /// Puts `scene` on the device in place of the current one.
    pub fn replace(&mut self, scene: &Scene) {
        self.renderer.forget_textures();
        self.scene = self.renderer.upload(scene);
    }

    /// Draws at `size` from now on; the same size keeps the targets.
    pub fn resize(&mut self, size: [u32; 2]) {
        if self.targets.size == size {
            return;
        }
        let Renderer { device, queue, .. } = &self.renderer;
        let (device, queue) = (device.clone(), queue.clone());
        self.renderer.resize(&device, &queue, size);
        self.targets = Targets::new(&device, size);
    }

    /// Renders one frame and returns its pixels, RGBA, row-major.
    ///
    /// # Errors
    /// The GPU frame could not be read back.
    pub fn read(&mut self, camera: &Camera, time: f32) -> Result<Vec<u8>, Box<dyn Error>> {
        let (pixels, _) = frame_into(
            &self.renderer,
            &self.scene,
            camera,
            &self.targets,
            time,
            None,
            false,
            Map::Off,
        )?;
        Ok(pixels)
    }

    /// The skeleton a pose is applied to, once the scene has one.
    pub fn set_skeleton(&mut self, skeleton: Option<Arc<tgx::Skeleton>>) {
        self.scene.skeleton = skeleton;
        self.scene.pose_bones.set(None);
    }

    /// The clip the stage plays; `None` falls back to the pose.
    pub fn set_clip(&mut self, clip: Option<Arc<tgx::Clip>>) {
        self.scene.clip = clip;
        self.scene.pose_bones.set(None);
    }

    /// The static pose the stage stands in, `None` for the bind pose. The
    /// matrices are walked once, here, not every frame.
    pub fn set_pose(&mut self, pose: Option<viewer::Pose>) {
        self.scene.pose = pose;
        self.scene.pose_bones.set(None);
    }
}

/// The offscreen RGBA of `scene` at `size`: the bytes the shell swizzles
/// into its `RenderImage`, for the selftest to compare against the element.
///
/// # Errors
/// No adapter, device or readable frame.
pub fn stage_bytes(
    scene: &Scene,
    camera: &Camera,
    size: [u32; 2],
) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut stage = StageView::new(scene, size)?;
    stage.read(camera, 0.0)
}

/// The GPUI bridge, measured: the stage rendered offscreen, read back, and
/// swizzled to the BGRA `RenderImage` GPUI takes, `frames` times over.
///
/// An interaction frame is the whole of it; a frame where nothing moved
/// must copy nothing, so a second call with the same camera and no
/// animation reads the cached buffer instead (the idle state).
pub fn bridge_bench(
    scene: &Scene,
    camera: &Camera,
    width: u32,
    height: u32,
    frames: u32,
    studio: bool,
    self_shadow: bool,
    ssao: bool,
) -> Result<(), Box<dyn Error>> {
    let (renderer, gpu_scene) = open(scene, studio, self_shadow, ssao, [width, height])?;
    // One warm frame: pipelines, textures, the shadow map.
    let _ = frame(
        &renderer,
        &gpu_scene,
        camera,
        width,
        height,
        0.0,
        None,
        false,
        Map::Off,
    )?;
    let mut render_ms = 0.0f64;
    let mut swizzle_ms = 0.0f64;
    let mut bytes = Vec::new();
    for index in 0..frames {
        let time = index as f32 * 0.016;
        let started = std::time::Instant::now();
        let (pixels, _) = frame(
            &renderer,
            &gpu_scene,
            camera,
            width,
            height,
            time,
            None,
            false,
            Map::Off,
        )?;
        render_ms += started.elapsed().as_secs_f64() * 1e3;
        let started = std::time::Instant::now();
        bytes.clear();
        bytes.reserve(pixels.len());
        for pixel in pixels.as_chunks::<4>().0 {
            bytes.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
        }
        swizzle_ms += started.elapsed().as_secs_f64() * 1e3;
    }
    let count = f64::from(frames.max(1));
    say!(
        "bridge {width}x{height}: interaction frame {:.2} ms (render+readback {:.2}, bgra {:.2}), {} KiB per frame",
        (render_ms + swizzle_ms) / count,
        render_ms / count,
        swizzle_ms / count,
        bytes.len() / 1024
    );
    // Idle: the same frame twice. The second call renders nothing and
    // copies nothing; this is what a still window costs.
    let started = std::time::Instant::now();
    let cached = frame(
        &renderer,
        &gpu_scene,
        camera,
        width,
        height,
        0.0,
        None,
        false,
        Map::Off,
    )?;
    let idle_ms = started.elapsed().as_secs_f64() * 1e3;
    say!(
        "bridge {width}x{height}: idle readback 0 (cached {} KiB, re-render to prove the path {:.2} ms)",
        cached.0.len() / 1024,
        idle_ms
    );
    Ok(())
}

/// The batch audit: one frame per batch with the rest left out, the full
/// frame for reference, and the table that names them.
pub fn debug_batches(
    scene: &Scene,
    camera: &Camera,
    width: u32,
    height: u32,
    time: f32,
    studio: bool,
    self_shadow: bool,
    ssao: bool,
    dir: &str,
) -> Result<(), Box<dyn Error>> {
    let (renderer, gpu_scene) = open(scene, studio, self_shadow, ssao, [width, height])?;
    std::fs::create_dir_all(dir)?;
    std::fs::write(format!("{dir}/batches.tsv"), gpu_scene.table())?;
    for index in 0..gpu_scene.batches.len() {
        let (pixels, _) = frame(
            &renderer,
            &gpu_scene,
            camera,
            width,
            height,
            time,
            Some(index),
            false,
            Map::Off,
        )?;
        save(
            pixels,
            width,
            height,
            &format!("{dir}/batch-{index:02}.png"),
        )?;
    }
    let (pixels, _) = frame(
        &renderer,
        &gpu_scene,
        camera,
        width,
        height,
        time,
        None,
        false,
        Map::Off,
    )?;
    save(pixels, width, height, &format!("{dir}/all.png"))?;
    detail!("{} batches written to {dir}", gpu_scene.batches.len());
    Ok(())
}
