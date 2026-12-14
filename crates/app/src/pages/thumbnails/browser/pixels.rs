use super::session::{ITEM_BUDGET, SESSION};
use super::share::PREVIEW_SIZE;
use crate::pages::thumbnails::stance::{Stance, stance_of};
use crate::{
    core::motion::Animation,
    core::outfit::{Payload, Slot, SlotPick, WeaponPick},
    core::pose::PoseAngles,
    pages::stage::browser::{Learn, Want, cdn, evict, is_cached, load, pose_of},
};
use js_sys::Promise;
use leptos::{
    prelude::*,
    wasm_bindgen::{Clamped, JsCast, JsValue},
};
use std::rc::Rc;
use viewer::{Clip, Rig, Scene, Skeleton};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, CanvasRenderingContext2d, HtmlCanvasElement, ImageData};

const PORTRAIT_ZOOM: f32 = 1.22;

/// Pixels of a portrait: 3:4, twice the size a card shows.
const PORTRAIT_SIZE: (u32, u32) = (480, 640);

/// WebP quality of a portrait, 0 to 1.
pub(super) const QUALITY: f64 = 0.88;

/// How a picture is framed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Frame {
    /// A card's portrait: 3:4, standing back so the weapon stays in.
    Portrait,
    /// The gallery's preview: the stage's own framing.
    Gallery,
}

impl Frame {
    fn size(self) -> (u32, u32) {
        match self {
            Self::Portrait => PORTRAIT_SIZE,
            Self::Gallery => PREVIEW_SIZE,
        }
    }
}

/// Draws the guardian of `payload` in its stance in the shared scene:
/// RGBA rows of `frame`'s size.
pub(super) async fn pixels(payload: &Payload, frame: Frame, epoch: u64) -> Result<Vec<u8>, String> {
    let stance = stance_of(payload);
    let body = payload.body;
    let armor = Slot::ALL.map(|slot| {
        let pick = payload.slots.get(&slot).map(SlotPick::from);
        Want::slot(
            pick.unwrap_or_default(),
            payload.class.default_armor(slot),
            body,
        )
    });
    // An emote has no hand for the weapon: it stays out.
    let held = stance.holds_weapon().then(|| {
        Want::weapon(
            payload
                .weapon
                .as_ref()
                .map_or_else(WeaponPick::default, WeaponPick::from),
            body,
        )
    });
    remember(armor.iter().chain(&held));
    let skeleton = skeleton(epoch).await?;
    let rig = rig_of(stance, payload, &skeleton, epoch).await?;
    // The names are the editor's business.
    let learn: Learn = Rc::new(|_, _| {});
    let (armor, held) = futures_util::future::try_join(
        futures_util::future::try_join_all(armor.map(|want| load(want, learn.clone()))),
        async {
            match held {
                Some(want) => load(want, learn.clone()).await.map(Some),
                None => Ok(None),
            }
        },
    )
    .await?;
    SESSION.with_borrow_mut(|session| {
        if !session.current(epoch) {
            return Err("the page was left".to_owned());
        }
        let renderer = match session.renderer.take() {
            Some(renderer) => renderer,
            None => Renderer::new()?,
        };
        Ok(session
            .renderer
            .insert(renderer)
            .draw(&armor, held.as_ref(), &rig, frame))
    })
}

/// The skeleton in `stance`.
async fn rig_of(
    stance: Stance,
    payload: &Payload,
    skeleton: &Skeleton,
    epoch: u64,
) -> Result<Rig, String> {
    let angles = match stance {
        Stance::Own => payload.pose.clone().unwrap_or_default(),
        Stance::Preset(preset) => PoseAngles::preset(preset),
        Stance::Emote(animation, share) => {
            let clip = clip(animation, skeleton, epoch).await?;
            return Ok(Rig::animated(skeleton, &clip.at(share * clip.duration())));
        }
    };
    Ok(Rig::new(skeleton, &pose_of(&angles)))
}

/// An emote's frames, downloaded once per visit.
async fn clip(animation: Animation, skeleton: &Skeleton, epoch: u64) -> Result<Rc<Clip>, String> {
    if let Some(known) = SESSION.with_borrow(|session| session.clips.get(animation.id()).cloned()) {
        return Ok(known);
    }
    let clip = Rc::new(
        cdn()
            .animation(animation.clip(), skeleton)
            .await
            .map_err(|e| e.to_string())?,
    );
    SESSION.with_borrow_mut(|session| {
        if session.current(epoch) {
            session.clips.insert(animation.id(), clip.clone());
        }
    });
    Ok(clip)
}

/// The skeleton, downloaded once per visit.
pub(super) async fn skeleton(epoch: u64) -> Result<Skeleton, String> {
    if let Some(known) = SESSION.with_borrow(|session| session.skeleton.clone()) {
        return Ok(known);
    }
    let skeleton = cdn().skeleton().await.map_err(|e| e.to_string())?;
    SESSION.with_borrow_mut(|session| {
        if session.current(epoch) {
            session.skeleton = Some(skeleton.clone());
        }
    });
    Ok(skeleton)
}

/// Notes the items a render is about to use as the most recent, and
/// evicts the oldest beyond [`ITEM_BUDGET`] from the stage's cache. Items
/// the editor had decoded already are left alone.
fn remember<'a>(wants: impl Iterator<Item = &'a Want>) {
    SESSION.with_borrow_mut(|session| {
        for item in wants.flat_map(|want| want.items()) {
            if let Some(at) = session.kept.iter().position(|kept| *kept == item) {
                session.kept.remove(at);
                session.kept.push_back(item);
            } else if !is_cached(item.0, item.1) {
                session.kept.push_back(item);
            }
        }
        while session.kept.len() > ITEM_BUDGET {
            if let Some((hash, body)) = session.kept.pop_front() {
                evict(hash, body);
            }
        }
    });
}

/// The one offscreen scene: a canvas that is never in the page.
pub(super) struct Renderer {
    pub(super) scene: Scene,
    pub(super) canvas: HtmlCanvasElement,
    /// The camera stands back by [`PORTRAIT_ZOOM`].
    pub(super) back: bool,
}

type Loaded = (Rc<viewer::LoadedItem>, Option<Rc<viewer::LoadedItem>>);

impl Renderer {
    pub(super) fn new() -> Result<Self, String> {
        let canvas = new_canvas()?;
        let scene =
            Scene::from_canvas(&canvas, viewer::Quality::Full).map_err(|e| e.to_string())?;
        Ok(Self {
            scene,
            canvas,
            back: false,
        })
    }

    /// The guardian in `rig`, wearing `armor` (in slot order) and
    /// holding `held` if given, as RGBA rows framed as `frame` says.
    fn draw(
        &mut self,
        armor: &[Loaded],
        held: Option<&Loaded>,
        rig: &Rig,
        frame: Frame,
    ) -> Vec<u8> {
        let back = frame == Frame::Portrait;
        if back != self.back {
            self.scene.zoom(if back {
                PORTRAIT_ZOOM
            } else {
                1.0 / PORTRAIT_ZOOM
            });
            self.back = back;
        }
        for (index, (model, shader)) in armor.iter().enumerate() {
            self.scene
                .set_slot(index, Some(model.as_ref()), shader.as_deref());
        }
        self.scene.set_weapon(
            held.map(|held| held.0.as_ref()),
            held.and_then(|held| held.1.as_deref()),
        );
        self.scene.set_pose(Some(rig));
        let (width, height) = frame.size();
        self.scene.snapshot(width, height)
    }

    /// Frees the GPU resources and asks the browser to drop the context
    /// now, not when the canvas is collected.
    pub(super) fn release(self) {
        let Self { scene, canvas, .. } = self;
        drop(scene);
        let context = canvas
            .get_context("webgl2")
            .ok()
            .flatten()
            .and_then(|context| context.dyn_into::<web_sys::WebGl2RenderingContext>().ok());
        if let Some(context) = context
            && let Ok(Some(extension)) = context.get_extension("WEBGL_lose_context")
        {
            extension
                .unchecked_into::<web_sys::WebglLoseContext>()
                .lose_context();
        }
    }
}

fn new_canvas() -> Result<HtmlCanvasElement, String> {
    document()
        .create_element("canvas")
        .map_err(describe)?
        .dyn_into()
        .map_err(|_| "not a canvas".to_owned())
}

/// `pixels` drawn on a scratch 2D canvas of `size`.
pub(super) fn paint(
    pixels: &[u8],
    (width, height): (u32, u32),
) -> Result<HtmlCanvasElement, String> {
    let canvas = new_canvas()?;
    canvas.set_width(width);
    canvas.set_height(height);
    let context: CanvasRenderingContext2d = canvas
        .get_context("2d")
        .map_err(describe)?
        .ok_or("no 2D context")?
        .dyn_into()
        .map_err(|_| "not a 2D context".to_owned())?;
    let image = ImageData::new_with_u8_clamped_array_and_sh(Clamped(pixels), width, height)
        .map_err(describe)?;
    context.put_image_data(&image, 0.0, 0.0).map_err(describe)?;
    Ok(canvas)
}

/// A portrait as a WebP (a PNG in a browser that cannot encode WebP).
pub(super) async fn encode_blob(pixels: &[u8]) -> Result<Blob, String> {
    let canvas = paint(pixels, PORTRAIT_SIZE)?;
    let blob = Promise::new(&mut |resolve, _| {
        let _ = canvas.to_blob_with_type_and_encoder_options(
            &resolve,
            "image/webp",
            &JsValue::from_f64(QUALITY),
        );
    });
    JsFuture::from(blob)
        .await
        .ok()
        .and_then(|blob| blob.dyn_into().ok())
        .ok_or_else(|| "the picture could not be encoded".to_owned())
}

pub(super) async fn sleep(ms: i32) {
    let done = Promise::new(&mut |resolve, _| {
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
    });
    let _ = JsFuture::from(done).await;
}

pub(super) fn describe(error: JsValue) -> String {
    error.as_string().unwrap_or_else(|| format!("{error:?}"))
}
