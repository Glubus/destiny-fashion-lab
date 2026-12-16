//! The scene behind the stage: the reloads an outfit change asks for, the cache of loaded scenes, and the stage frames.

use std::sync::Arc;
use std::time::Duration;

use gpui::{Context, RenderImage};

use super::Shell;
use crate::gpu::StageView;
use crate::item;
use crate::log::detail;
use crate::math::Camera;
use crate::panel;

/// The shell's scene cache key: the class, the shader and the sorted item
/// hashes (order-independent).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneKey {
    class: String,
    shader: u32,
    items: Vec<u32>,
}

impl SceneKey {
    #[must_use]
    pub fn of(outfit: &panel::Outfit) -> Self {
        let mut items: Vec<u32> = outfit.items.iter().map(|(_, hash)| *hash).collect();
        items.sort_unstable();
        Self {
            class: outfit.class.clone(),
            shader: outfit.shader.unwrap_or(0),
            items,
        }
    }
}

/// The scenes already loaded, at most [`SceneCache::CAPACITY`], least
/// recently used evicted first.
#[derive(Default)]
pub struct SceneCache {
    entries: Vec<(SceneKey, item::Scene)>,
    pub hits: u32,
    pub misses: u32,
}

impl SceneCache {
    /// Eight scenes is about 80-100 MB of vertices and plates.
    pub const CAPACITY: usize = 8;

    /// The scene for `key`, moved to the most recently used end.
    pub fn take(&mut self, key: &SceneKey) -> Option<item::Scene> {
        let at = self.entries.iter().position(|(known, _)| known == key)?;
        let (key, scene) = self.entries.remove(at);
        let copy = scene.clone();
        self.entries.push((key, scene));
        self.hits += 1;
        Some(copy)
    }

    /// Adds a scene, evicting the least recently used past the capacity.
    pub fn insert(&mut self, key: SceneKey, scene: &item::Scene) {
        if self.entries.iter().any(|(known, _)| *known == key) {
            return;
        }
        if self.entries.len() >= Self::CAPACITY {
            self.entries.remove(0);
        }
        self.entries.push((key, scene.clone()));
    }

    /// How many scenes are kept.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

/// A load on its own thread: its reply, when it started, and the outfit it loads (the panel may have moved on by the time it lands).
pub(super) struct SceneLoad {
    reply: std::sync::mpsc::Receiver<Result<item::Scene, String>>,
    started: std::time::Instant,
    key: SceneKey,
}

/// The scene `outfit` wears, as the shell loads every outfit.
fn load_outfit(outfit: &panel::Outfit) -> Result<item::Scene, String> {
    item::load(
        &outfit.class,
        outfit.shader.unwrap_or(0),
        item::ORIGIN,
        &outfit.items,
        true,
        None,
        true,
        true,
        false,
    )
    .map_err(|error| error.to_string())
}

impl Shell {
    /// Starts the reload a click asked for on its own thread: the click
    /// returns at once, the rail shows `loading…`, and `poll_reload` installs
    /// the scene when the thread is done. `None` when nothing was owed. A
    /// click while a load runs stays owed: `poll_reload` starts it when that
    /// load lands.
    pub fn begin_reload(&mut self) -> Option<String> {
        if self.loading.is_some() {
            return None;
        }
        let outfit = self.take_reload()?;
        let key = SceneKey::of(&outfit);
        if let Some(scene) = self.cache.take(&key) {
            let started = std::time::Instant::now();
            self.install(scene);
            return Some(format!("cached, {} µs", started.elapsed().as_micros()));
        }
        self.cache.misses += 1;
        let (sender, reply) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(load_outfit(&outfit));
        });
        self.loading = Some(SceneLoad {
            reply,
            started: std::time::Instant::now(),
            key,
        });
        self.status = "loading…".to_owned();
        Some("loading…".to_owned())
    }

    /// Whether a load is in flight, as the rail shows it.
    #[must_use]
    pub fn is_loading(&self) -> bool {
        self.loading.is_some()
    }

    /// Installs the scene the thread loaded, when it has landed. Returns
    /// the status line once, and `None` while still loading or idle.
    /// A load that lands while a newer outfit is owed is cached but not
    /// shown, and the owed one starts at once.
    pub fn poll_reload(&mut self) -> Option<String> {
        let load = self.loading.as_ref()?;
        let result = match load.reply.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err("the loader stopped".to_owned())
            }
        };
        let SceneLoad { started, key, .. } = self.loading.take()?;
        let elapsed = started.elapsed().as_secs_f32();
        let landed = match result {
            Ok(scene) => {
                let name = scene.name.clone();
                self.cache.insert(key, &scene);
                if self.pending.is_none() {
                    self.install(scene);
                }
                format!("{name} in {elapsed:.1} s")
            }
            Err(error) => format!("reload failed after {elapsed:.1} s: {error}"),
        };
        Some(self.begin_reload().unwrap_or(landed))
    }

    /// Polls the load and the icons until they land, then repaints: the
    /// click handlers start this so the shell never sits on a finished load.
    pub(super) fn watch(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(60))
                    .await;
                let idle = this
                    .update(cx, |this, cx| {
                        let landed = this.poll_reload();
                        if let Some(status) = landed {
                            this.status = status;
                        }
                        this.start_icon_downloads(cx);
                        cx.notify();
                        !this.is_loading()
                    })
                    .unwrap_or(true);
                if idle {
                    break;
                }
            }
        })
        .detach();
    }

    /// The reload a click asked for, loaded here and now: the UI thread
    /// blocks for the load. `None` when nothing was owed or the load failed.
    pub fn start_reload(&mut self) -> Option<String> {
        let outfit = self.take_reload()?;
        let started = std::time::Instant::now();
        detail!("ui: reload blocked the UI for the load");
        let scene = match load_outfit(&outfit) {
            Ok(scene) => scene,
            Err(error) => return Some(format!("reload failed: {error}")),
        };
        let name = scene.name.clone();
        self.camera = Some(Camera::framing(scene.min, scene.max));
        self.scene = Some(scene);
        self.stages.clear();
        self.image = None;
        self.stage_dirty = true;
        Some(format!(
            "{name} in {:.1} s (blocking)",
            started.elapsed().as_secs_f32()
        ))
    }

    /// Installs a scene the same way a load does: the camera frames it, the
    /// stage's device data is dropped, the image cleared, a frame owed.
    pub fn install(&mut self, mut scene: item::Scene) {
        self.camera = Some(Camera::framing(scene.min, scene.max));
        scene.pose.clone_from(&self.pose);
        if self.clip.is_some() {
            scene.clip.clone_from(&self.clip);
        }
        self.scene = Some(scene);
        self.stages.clear();
        self.image = None;
        self.stage_dirty = true;
    }

    /// The image the stage element would draw at `size`: one render and
    /// one swizzle, the same bytes the element receives.
    pub fn stage_image(&mut self, size: [u32; 2]) -> Option<Arc<RenderImage>> {
        self.frame_for(size)
    }

    /// A reload is owed to the caller: the outfit, counted.
    pub(super) fn request_reload(&mut self) {
        self.pending = Some(self.panel.outfit());
        self.reloads += 1;
        self.stage_dirty = true;
    }

    /// Reloads what the panel wears now, as a click on another outfit
    /// does: the cache answers the second ask for the same look.
    pub fn reload_current(&mut self) -> Option<String> {
        self.request_reload();
        self.begin_reload()
    }

    /// The reload the rail asked for, taken once.
    pub fn take_reload(&mut self) -> Option<panel::Outfit> {
        self.pending.take()
    }

    /// How many reloads the rail has asked for.
    #[must_use]
    pub fn reloads(&self) -> u32 {
        self.reloads
    }

    /// The stage's pixels rebuilt for `size`: one render, one swizzle to the
    /// BGRA `RenderImage` GPUI takes. `None` where unbuilt or broken.
    pub(super) fn frame_for(&mut self, size: [u32; 2]) -> Option<Arc<RenderImage>> {
        let camera = self.camera?;
        // While a drag runs the stage renders at half the resolution: a
        // quarter of the pixels, the same picture, and the release's full
        // frame is the one that stays. The element stretches either size.
        let preview = if self.dragging {
            [(size[0] / 2).max(1), (size[1] / 2).max(1)]
        } else {
            size
        };
        let (pose, clip, clip_time) = (self.pose.clone(), self.clip.clone(), self.clip_time);
        if let Some(stage) = self.stage_for(preview) {
            stage.set_pose(pose.clone());
            stage.set_clip(clip.clone());
        }
        let owed = self.take_stage_redraw();
        if !owed && self.image.is_some() {
            return self.image.clone();
        }
        let started = std::time::Instant::now();
        let (width, height) = (preview[0], preview[1]);
        self.last_frame_size = preview;
        let stage = self.stage_for(preview)?;
        let mut pixels = match stage.read(&camera, clip_time) {
            Ok(pixels) => pixels,
            Err(error) => {
                detail!("ui: stage read failed: {error}");
                return self.image.clone();
            }
        };
        // BGRA in place: GPUI's frames are `b`, `g`, `r`, `a`, and the
        // readback is already `a`-last RGBA, so the two ends swap and the
        // buffer is handed over without a second allocation or copy.
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let buffer = image::RgbaImage::from_raw(width, height, pixels)?;
        let render = RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)]);
        detail!("ui: stage {width}x{height} in {:?}", started.elapsed());
        self.image = Some(Arc::new(render));
        self.image.clone()
    }

    /// The stage at `size`, from the cache; a new size builds one and the
    /// oldest of the three goes.
    pub(super) fn stage_for(&mut self, size: [u32; 2]) -> Option<&mut StageView> {
        if let Some(at) = self.stages.iter().position(|(known, _)| *known == size) {
            let entry = self.stages.remove(at);
            self.stages.push(entry);
            return self.stages.last_mut().map(|(_, stage)| stage);
        }
        let stage = StageView::new(self.scene.as_ref()?, size).ok()?;
        if self.stages.len() >= 3 {
            self.stages.remove(0);
        }
        self.stages.push((size, stage));
        self.stage_dirty = true;
        self.stages.last_mut().map(|(_, stage)| stage)
    }

    /// Whether a stage render is owed, and clears it: the bridge's counter.
    pub fn take_stage_redraw(&mut self) -> bool {
        let owed = std::mem::take(&mut self.stage_dirty);
        if owed {
            self.redraws.set(self.redraws.get() + 1);
        }
        owed
    }

    /// The stage renders asked for so far.
    #[must_use]
    pub fn redraws(&self) -> u32 {
        self.redraws.get()
    }
}
