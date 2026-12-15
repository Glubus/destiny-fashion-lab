//! The native shell: a winit window with a wgpu surface, orbit controls and
//! the decoded item on stage.

use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

use crate::gpu::{self, GpuScene, Renderer};
use crate::item::Scene;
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
    frames: u32,
    title_clock: Instant,
}

struct App {
    scene: Scene,
    state: Option<State>,
}

impl State {
    fn new(
        window: Arc<Window>,
        event_loop: &ActiveEventLoop,
        scene: &Scene,
    ) -> Result<Self, Box<dyn Error>> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(event_loop.owned_display_handle()),
        ));
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))?;
        eprintln!("adapter: {:?}", adapter.get_info());
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("native-poc"),
                ..Default::default()
            }))?;
        let size = window.inner_size();
        let (width, height) = (size.width.max(1), size.height.max(1));
        let mut config = surface
            .get_default_config(&adapter, width, height)
            .ok_or("surface has no default configuration")?;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        let camera = Camera::framing(scene.min, scene.max);
        let renderer = Renderer::new(device, queue, config.format);
        let gpu_scene = renderer.upload(scene);
        let depth = gpu::create_depth(&renderer.device, config.width, config.height);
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
            frames: 0,
            title_clock: Instant::now(),
        })
    }

    fn render(&mut self) -> Result<(), Box<dyn Error>> {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.renderer.device, &self.config);
                return Ok(());
            }
            _ => return Ok(()),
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
        );
        self.renderer.queue.submit(Some(encoder.finish()));
        self.renderer.queue.present(frame);

        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        if self.auto_rotate && !self.dragging {
            self.camera.yaw += dt * 0.35;
        }
        self.frames += 1;
        let elapsed = now.duration_since(self.title_clock);
        if elapsed >= Duration::from_secs(1) {
            let fps = self.frames as f32 / elapsed.as_secs_f32();
            self.window.set_title(&format!(
                "DFL native POC (wgpu) — {} — {:.0} fps",
                self.name, fps
            ));
            self.frames = 0;
            self.title_clock = now;
        }
        Ok(())
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title(format!("DFL native POC (wgpu) — {}", self.scene.name))
            .with_inner_size(LogicalSize::new(1100.0, 800.0));
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                eprintln!("window creation failed: {error}");
                event_loop.exit();
                return;
            }
        };
        match State::new(window, event_loop, &self.scene) {
            Ok(state) => {
                state.window.request_redraw();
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
                    return;
                }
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
                state.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = state.render() {
                    eprintln!("render failed: {error}");
                    event_loop.exit();
                    return;
                }
                state.window.request_redraw();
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
                }
                state.cursor = Some(current);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(position) => (position.y / 60.0) as f32,
                };
                state.camera.zoom((-lines * 0.1).exp());
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state != ElementState::Pressed || event.repeat {
                    return;
                }
                match event.logical_key.as_ref() {
                    Key::Named(NamedKey::Escape) => event_loop.exit(),
                    Key::Named(NamedKey::Space) => state.auto_rotate = !state.auto_rotate,
                    Key::Character(c) if c == "r" || c == "R" => state.camera.reset(),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {}
}

pub fn run(scene: Scene) -> Result<(), Box<dyn Error>> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App { scene, state: None };
    event_loop.run_app(&mut app)?;
    Ok(())
}
