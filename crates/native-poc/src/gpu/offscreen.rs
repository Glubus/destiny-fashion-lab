//! Frames without a window: a device of its own, targets, readback, and the
//! shell's stage on top of them.

use std::error::Error;
use std::sync::Arc;

use super::pipeline::create_depth;
use super::{GpuScene, LayerRanges, Map, Renderer};
use crate::item::Scene;
use crate::log::{detail, say};
use crate::math::Camera;

/// Device, queue and renderer for a headless frame.
pub(super) fn open(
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
pub(super) fn frame(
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
            depth: create_depth(device, width, height),
            output,
            padded,
        }
    }
}

/// Maps `buffer` for reading and waits until the GPU is done with it.
fn map_read(device: &wgpu::Device, buffer: &wgpu::Buffer) -> Result<(), Box<dyn Error>> {
    let (tx, rx) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
    device.poll(wgpu::PollType::wait_indefinitely())?;
    rx.recv()??;
    Ok(())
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
    map_read(&renderer.device, output)?;
    let ms = if let Some((_, staging)) = &timing {
        map_read(&renderer.device, staging)?;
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

pub(super) fn save(
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    path: &str,
) -> Result<(), Box<dyn Error>> {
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
