//! The native shell: a winit window with a wgpu surface, orbit controls and
//! the decoded item on stage.

use std::collections::HashSet;
use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

use crate::gpu::{self, GpuScene, Renderer};
use crate::item::Scene;
use crate::log::{detail, say};

use crate::math::Camera;

struct State {
    name: String,
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    scene: GpuScene,
    depth: wgpu::TextureView,
    camera: Camera,
    dragging: bool,
    cursor: Option<(f64, f64)>,
    auto_rotate: bool,
    last_frame: Instant,
    started: Instant,
    frames: u32,
    title_clock: Instant,
    /// Set by the device lost callback: the loop stops on the next wait.
    lost: Arc<AtomicBool>,
    occluded: bool,
    /// Conditions already reported, so a broken frame does not spam.
    noticed: HashSet<&'static str>,
    /// Frames that could not be drawn in a row.
    failures: u32,
    /// The startup frame rate has been reported.
    reported_fps: bool,
    /// The title already says the loop is idle.
    idle_shown: bool,
    /// Minimized or zero-sized: draw nothing until it comes back.
    minimized: bool,
}

struct App {
    scene: Scene,
    state: Option<State>,
    /// Start visible and focused instead of minimized behind everything.
    windowed: bool,
    /// Draw the studio around the guardian.
    studio: bool,
    /// The armour's own key-light shadow, and the occlusion.
    self_shadow: bool,
    ssao: bool,
}

impl State {
    #[allow(clippy::too_many_arguments, reason = "one more pipeline switch")]
    fn new(
        window: Arc<Window>,
        event_loop: &ActiveEventLoop,
        scene: &Scene,
        studio: bool,
        self_shadow: bool,
        ssao: bool,
    ) -> Result<Self, Box<dyn Error>> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle_from_env(
                Box::new(event_loop.owned_display_handle()),
            ));
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))?;
        let info = adapter.get_info();
        say!("adapter: {} ({:?})", info.name, info.backend);
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("native-poc"),
                ..Default::default()
            }))?;
        let lost = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&lost);
        device.set_device_lost_callback(move |reason, message| {
            eprintln!("device lost: {reason:?}: {message}");
            flag.store(true, Ordering::Relaxed);
        });
        let size = window.inner_size();
        let (width, height) = (size.width.max(1), size.height.max(1));
        let mut config = surface
            .get_default_config(&adapter, width, height)
            .ok_or("surface has no default configuration")?;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        let camera = Camera::framing(scene.min, scene.max);
        let size = window.inner_size();
        let mut renderer = Renderer::new(
            device,
            queue,
            config.format,
            studio,
            self_shadow,
            ssao,
            [size.width.max(1), size.height.max(1)],
        );
        let gpu_scene = renderer.upload(scene);
        let depth = gpu::create_depth(&renderer.device, config.width, config.height);
        // A minimized window (it starts that way) draws nothing and the
        // title says so; a restore resizes it back to life.
        let minimized = window.is_minimized().unwrap_or(false);
        Ok(Self {
            name: scene.name.clone(),
            window,
            surface,
            config,
            renderer,
            scene: gpu_scene,
            depth,
            camera,
            dragging: false,
            cursor: None,
            auto_rotate: true,
            last_frame: Instant::now(),
            started: Instant::now(),
            frames: 0,
            title_clock: Instant::now(),
            lost,
            occluded: false,
            noticed: HashSet::new(),
            failures: 0,
            reported_fps: false,
            idle_shown: false,
            minimized,
        })
    }

    /// Draws one frame; `false` when the surface gave none this time
    /// (timeout, occluded, lost or broken surface), which is not fatal.
    ///
    /// # Errors
    /// The surface stays broken after trying to reconfigure it.
    fn render(&mut self) -> Result<bool, Box<dyn Error>> {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Timeout => {
                self.notice("surface timeout, skipping frames");
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Occluded => return Ok(false),
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.notice("surface outdated, reconfiguring");
                self.surface.configure(&self.renderer.device, &self.config);
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                self.notice("surface lost, reconfiguring");
                self.failed("surface lost again after reconfiguring")?;
                self.surface.configure(&self.renderer.device, &self.config);
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                self.notice("surface validation error, skipping frames");
                self.failed("surface validation keeps failing")?;
                return Ok(false);
            }
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder =
            self.renderer
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("frame"),
                });
        self.renderer.render(
            &mut encoder,
            &view,
            &self.depth,
            [self.config.width, self.config.height],
            &self.scene,
            &self.camera,
            self.started.elapsed().as_secs_f32(),
            None,
            None,
        );
        self.renderer.queue.submit(Some(encoder.finish()));
        self.renderer.queue.present(frame);

        let now = Instant::now();
        // Clamped: the loop may have slept for minutes, which must not spin
        // the camera round on the first frame back.
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        if self.auto_rotate && !self.dragging {
            self.camera.yaw += dt * 0.35;
        }
        if self.frames == 0 {
            self.title_clock = now;
        }
        self.frames += 1;
        let elapsed = now.duration_since(self.title_clock);
        if elapsed >= Duration::from_secs(1) {
            let fps = self.frames as f32 / elapsed.as_secs_f32();
            self.window.set_title(&format!(
                "DFL native POC (wgpu) — {} — {:.0} fps",
                self.name, fps
            ));
            if self.scene.clip_time().is_some() {
                detail!("pose {:.0} µs, {:.0} fps", self.scene.pose_micros(), fps);
                if !self.reported_fps {
                    self.reported_fps = true;
                    say!("fps {fps:.0}");
                }
            }
            self.frames = 0;
            self.title_clock = now;
        }
        self.failures = 0;
        self.idle_shown = false;
        Ok(true)
    }

    /// Counts a frame that could not be drawn, and gives up when the surface
    /// stays broken: spinning on it burns the GPU with nothing on screen.
    fn failed(&mut self, message: &'static str) -> Result<(), Box<dyn Error>> {
        self.failures += 1;
        if self.failures > 2 {
            return Err(message.into());
        }
        Ok(())
    }

    fn notice(&mut self, message: &'static str) {
        if self.noticed.insert(message) {
            eprintln!("{message}");
        }
    }

    /// Says in the title that the loop is idle: it draws no frames, so the
    /// live fps is zero until input or auto-rotation wakes it.
    fn rest_title(&mut self) {
        if self.idle_shown {
            return;
        }
        self.idle_shown = true;
        self.frames = 0;
        self.window
            .set_title(&format!("DFL native POC (wgpu) — {} — 0 fps", self.name));
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        // Never in front of the game the guardian is playing: the window is
        // created hidden, unfocused, and only ever shown minimized.
        let attributes = Window::default_attributes()
            .with_title(format!("DFL native POC (wgpu) — {}", self.scene.name))
            .with_inner_size(LogicalSize::new(1100.0, 800.0))
            .with_active(self.windowed)
            .with_visible(self.windowed);
        if !self.windowed {
            // Nothing is drawn until the window is shown: 0 fps, as the
            // console says.
            say!("fps 0 (window hidden: --windowed shows it)");
        }
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                eprintln!("window creation failed: {error}");
                event_loop.exit();
                return;
            }
        };
        match State::new(
            window,
            event_loop,
            &self.scene,
            self.studio,
            self.self_shadow,
            self.ssao,
        ) {
            Ok(mut state) => {
                if self.windowed {
                    state.window.request_redraw();
                } else {
                    // Mapped minimized, in one message pump pass so nothing
                    // ever paints on screen, and never activated.
                    state.window.set_visible(true);
                    state.window.set_minimized(true);
                    state.minimized = true;
                }
                self.state = Some(state);
            }
            Err(error) => {
                eprintln!("GPU setup failed: {error}");
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if size.width == 0 || size.height == 0 {
                    // Minimized: no surface to draw into until it is back.
                    state.minimized = true;
                    return;
                }
                state.minimized = false;
                state.config.width = size.width;
                state.config.height = size.height;
                state
                    .surface
                    .configure(&state.renderer.device, &state.config);
                state.depth = gpu::create_depth(
                    &state.renderer.device,
                    state.config.width,
                    state.config.height,
                );
                let device = state.renderer.device.clone();
                let queue = state.renderer.queue.clone();
                state
                    .renderer
                    .resize(&device, &queue, [state.config.width, state.config.height]);
                state.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = state.render() {
                    eprintln!("render failed: {error}");
                    event_loop.exit();
                }
            }
            WindowEvent::Occluded(occluded) => {
                state.occluded = occluded;
                if !occluded {
                    state.window.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: button_state,
                button: MouseButton::Left,
                ..
            } => {
                state.dragging = button_state == ElementState::Pressed;
                if state.dragging {
                    state.cursor = None;
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let current = (position.x, position.y);
                if state.dragging
                    && let Some((x, y)) = state.cursor
                {
                    let dx = (current.0 - x) as f32 * 0.01;
                    let dy = (current.1 - y) as f32 * 0.01;
                    state.camera.orbit(dx, dy);
                    state.window.request_redraw();
                }
                state.cursor = Some(current);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(position) => (position.y / 60.0) as f32,
                };
                state.camera.zoom((-lines * 0.1).exp());
                state.window.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state != ElementState::Pressed || event.repeat {
                    return;
                }
                match event.logical_key.as_ref() {
                    Key::Named(NamedKey::Escape) => event_loop.exit(),
                    Key::Named(NamedKey::Space) => {
                        state.auto_rotate = !state.auto_rotate;
                        state.window.request_redraw();
                    }
                    Key::Character(c) if c == "r" || c == "R" => {
                        state.camera.reset();
                        state.window.request_redraw();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if state.lost.load(Ordering::Relaxed) {
            eprintln!("device lost: stopping");
            event_loop.exit();
            return;
        }
        // Runs at the display's pace only while something moves: an
        // auto-rotating camera or an animated dye. Otherwise the loop
        // sleeps, waking on events.
        // A minimized or occluded window draws nothing at all: no redraws,
        // no GPU work, and the title says 0 fps.
        if (state.auto_rotate || state.scene.animated())
            && !state.dragging
            && !state.occluded
            && !state.minimized
        {
            event_loop.set_control_flow(ControlFlow::Poll);
            state.window.request_redraw();
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
            state.rest_title();
        }
    }
}

pub fn run(
    scene: Scene,
    windowed: bool,
    studio: bool,
    self_shadow: bool,
    ssao: bool,
) -> Result<(), Box<dyn Error>> {
    let event_loop = EventLoop::new()?;
    let mut app = App {
        scene,
        state: None,
        windowed,
        studio,
        self_shadow,
        ssao,
    };
    event_loop.run_app(&mut app)?;
    Ok(())
}
