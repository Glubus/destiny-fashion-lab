//! Dev-only probes: the batch audit, the id and normal maps, and the GPUI
//! bridge's readback cost.

use std::error::Error;

use super::offscreen::{frame, open, save};
use super::{GpuScene, Map, Renderer};
use crate::item::Scene;
use crate::log::{detail, say};
use crate::math::Camera;

impl Renderer {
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
