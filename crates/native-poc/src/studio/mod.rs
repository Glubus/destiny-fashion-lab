//! The studio around the guardian: environment probe, key light shadow,
//! floor and backdrop, ported from `viewer::studio` (the web viewer's
//! character screen). Without it the POC clears to a flat colour and metals
//! have nothing to reflect.

mod build;
mod draw;
mod environment;
mod pipelines;
mod prepare;
mod rig;
mod shadow;

use bytemuck::{Pod, Zeroable};

use crate::math::Camera;

const SHADER_ENV: &str = include_str!("../studio_env.wgsl");
const SHADER_BACKDROP: &str = concat!(
    include_str!("../studio_uniform.wgsl"),
    include_str!("../studio_backdrop.wgsl")
);
const SHADER_FLOOR: &str = concat!(
    include_str!("../studio_uniform.wgsl"),
    include_str!("../bones.wgsl"),
    include_str!("../studio_floor.wgsl")
);

/// Radius of the floor, in meters; it fades out well before its edge.
const FLOOR_RADIUS: f32 = 2.2;
/// Side of the key light's shadow map.
const SHADOW_SIZE: u32 = 2048;
/// Side of the environment cube's first level, and its mip count.
const ENV_SIZE: u32 = 256;
const ENV_MIPS: u32 = 6;
/// Equirect the probe is drawn into, as `studio::environment`.
const EQUIRECT: (u32, u32) = (1024, 512);
/// Samples per prefiltered texel: `prefilter_sample_count` of the web viewer.
const PREFILTER_SAMPLES: u32 = 512;
/// How much of the probe's ambient reaches the material. The rig keeps the
/// web's intensities; the probe is scaled down because ours is the chain's
/// average radiance, not three-d's irradiance convolution, and at full
/// strength it washes the rig out: measured on `--shader 0`, mean luminance
/// 20 % over the unlit frame and no contrast gain. At 0.1 the studio sits
/// 7 % under that frame with 16 % more spread (see the calibration table in
/// this turn's report).
const AMBIENT_SCALE: f32 = 0.08;

/// The studio's uniform block, mirroring `studio_uniform.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct StudioUniform {
    light_view_proj: [[f32; 4]; 4],
    key: [f32; 4],
    key_color: [f32; 4],
    fill: [f32; 4],
    fill_color: [f32; 4],
    rim0: [f32; 4],
    rim1: [f32; 4],
    rim_color: [f32; 4],
    ambient: [f32; 4],
    eye: [f32; 4],
    params: [f32; 4],
    center: [f32; 4],
    edge: [f32; 4],
    screen: [f32; 4],
    effects: [f32; 4],
}

/// Parameters of one environment pass.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct EnvParams {
    face: u32,
    mips: u32,
    roughness: f32,
    samples: u32,
}

/// The studio's GPU state and the passes that draw it.
pub struct Studio {
    pub enabled: bool,
    uniform: wgpu::Buffer,
    values: StudioUniform,
    env: wgpu::TextureView,
    env_texture: wgpu::Texture,
    shadow: wgpu::TextureView,
    sampler: wgpu::Sampler,
    comparison: wgpu::Sampler,
    backdrop: wgpu::RenderPipeline,
    floor: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    backdrop_bind: wgpu::BindGroup,
    floor_bind: wgpu::BindGroup,
    shadow_bind: wgpu::BindGroup,
    floor_mesh: wgpu::Buffer,
    floor_vertices: u32,
}

/// Display sRGB to linear.
fn linear(color: [f32; 3]) -> [f32; 3] {
    color.map(|c| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// An 8-bit sRGB colour as linear floats.
fn linear8(color: [u8; 3]) -> [f32; 3] {
    linear(color.map(|c| f32::from(c) / 255.0))
}

/// A triangle list of a flat disc of `radius`, at `centre`.
fn disc(centre: [f32; 3], radius: f32) -> Vec<[f32; 3]> {
    const SEGMENTS: usize = 64;
    let ring = |i: usize| {
        let angle = f32::from(u16::try_from(i % SEGMENTS).expect("few segments"))
            / f32::from(u16::try_from(SEGMENTS).expect("few segments"))
            * std::f32::consts::TAU;
        [
            centre[0] + radius * angle.cos(),
            centre[1],
            centre[2] + radius * angle.sin(),
        ]
    };
    (0..SEGMENTS)
        .flat_map(|i| [centre, ring(i), ring(i + 1)])
        .collect()
}

impl Studio {
    /// The key light's shadow map, and the comparison sampler that PCFs it.
    #[must_use]
    pub fn shadow(&self) -> &wgpu::TextureView {
        &self.shadow
    }

    /// The comparison sampler of the shadow map.
    #[must_use]
    pub fn comparison(&self) -> &wgpu::Sampler {
        &self.comparison
    }

    /// The probe cube and the uniform buffer the gear material binds.
    pub fn bindings(&self) -> (&wgpu::TextureView, &wgpu::Buffer) {
        (&self.env, &self.uniform)
    }

    /// The studio's uniform buffer alone, for the game materials.
    #[must_use]
    pub fn uniform(&self) -> &wgpu::Buffer {
        &self.uniform
    }

    /// Writes the values that change with the camera each frame.
    pub fn update(
        &self,
        queue: &wgpu::Queue,
        camera: &Camera,
        aspect: f32,
        self_shadow: bool,
        occlusion: bool,
    ) {
        if !self.enabled {
            return;
        }
        let mut values = self.values;
        values.effects = [f32::from(self_shadow), f32::from(occlusion), 0.0, 0.0];
        let eye = camera.eye();
        values.eye = [eye[0], eye[1], eye[2], 1.0];
        values.screen[0] = aspect;
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&values));
    }
}
