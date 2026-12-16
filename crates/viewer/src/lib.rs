//! Renders Destiny 2 armor with three-d (WebGL2 in the browser).
//!
//! - [`Cdn`] downloads an item's files and [`LoadedItem::from_files`]
//!   decodes them: meshes, composed texture plates, dye textures.
//! - [`Scene`] uploads loaded items into five armor slots, dyes them with a
//!   shader, and draws them with the D2 gear materials; a
//!   [`ViewShift`] moves the image on the canvas without moving the camera.
//!
//! Ported from [tgxm-loader](https://github.com/SolUnshadowed/tgxm-loader) (GPL-3.0).

#[cfg(target_arch = "wasm32")]
mod cache;
#[cfg(target_arch = "wasm32")]
mod decoder;
mod game;
mod load;
mod pose;
mod quality;
mod render;
mod ssao;
mod studio;
mod textures;

pub use load::{
    CatalogItem, Cdn, DownloadStore, Image, ItemGeometry, LoadedItem, Plates, Prefetch,
};
pub use pose::{Joint, Pose, Rig};
pub use quality::Quality;
pub use render::{SLOTS, Scene, ViewShift, take_shader_error};
pub use tgx::{Body, Clip, CoopTable, DyeAnimations, EffectTable, FRAME_RATE, Skeleton};
pub use three_d::{Context, RenderTarget};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("download of {0} failed: {1}")]
    Http(String, #[source] reqwest::Error),
    #[error("malformed bundle: {0}")]
    Bundle(String),
    #[error("offline: {0} is not in the local store")]
    Offline(String),
    #[error("item has no mobile content")]
    NoMobileContent,
    #[error("item has no gear file")]
    NoGear,
    #[error("malformed gear file: {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Tgx(#[from] tgx::Error),
    #[error("undecodable texture: {0}")]
    Image(#[from] image::ImageError),
    #[cfg(target_arch = "wasm32")]
    #[error("no WebGL2 context: {0}")]
    WebGl(String),
}

#[cfg(target_arch = "wasm32")]
impl Scene {
    /// A scene drawing into `canvas` through WebGL2, as `quality` says.
    ///
    /// # Errors
    /// [`Error::WebGl`] when the browser gives no WebGL2 context.
    pub fn from_canvas(
        canvas: &web_sys::HtmlCanvasElement,
        quality: Quality,
    ) -> Result<Self, Error> {
        use wasm_bindgen::JsCast;

        let options = web_sys::WebGlContextAttributes::new();
        options.set_antialias(quality == Quality::Full);
        let webgl = canvas
            .get_context_with_context_options("webgl2", &options)
            .map_err(|e| Error::WebGl(format!("{e:?}")))?
            .ok_or_else(|| Error::WebGl("unsupported".to_owned()))?
            .dyn_into::<web_sys::WebGl2RenderingContext>()
            .map_err(|_| Error::WebGl("not a WebGL2 context".to_owned()))?;
        let gl = three_d::context::Context::from_webgl2_context(webgl);
        #[expect(
            clippy::arc_with_non_send_sync,
            reason = "three-d takes an Arc; the browser context stays on its thread"
        )]
        let context = Context::from_gl_context(std::sync::Arc::new(gl))
            .map_err(|e| Error::WebGl(e.to_string()))?;
        Ok(Self::new(context, quality))
    }

    /// Draws a frame on the canvas.
    pub fn render_to_canvas(&mut self, width: u32, height: u32) {
        let target = RenderTarget::screen(self.context(), width, height);
        self.render(&target, width, height);
    }
}
