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

mod debug;
mod draw;
mod game;
mod offscreen;
mod pipeline;
mod setup;
pub(crate) mod shader;
mod textures;
mod uniforms;
mod upload;

pub use debug::{bridge_bench, debug_batches, debug_ids};
pub use offscreen::{StageView, adapter, snapshot, stage_bytes};
pub use pipeline::create_depth;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

use tgx::DyeAnimations;

use self::game::{GameDraw, GameLayout};
use self::textures::TextureKey;
use self::uniforms::{BonesUniform, MaterialUniform, pose_uniform, rig_uniform};
use crate::item::{Material, Stage, Vertex};
use crate::math::{multiply, rest_frame};
use crate::ssao::Ssao;
use crate::studio::Studio;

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

    /// Whether something moves on its own: a dye whose program is running.
    #[must_use]
    pub fn animated(&self) -> bool {
        self.animations.is_some() && self.batches.iter().any(|batch| batch.animated)
    }

    /// Drop the clip: the same batches drawn in the bind pose.
    fn bind_pose(&mut self) -> Option<Arc<tgx::Clip>> {
        self.clip.take()
    }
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
