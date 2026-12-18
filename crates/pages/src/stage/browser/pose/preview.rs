use crate::stage::browser::pose::{apply_pose, pose_of, update_rig};
use crate::stage::browser::state::{POSE, with_state};
use leptos::prelude::*;
use web_sys::HtmlCanvasElement;

/// Size of the preview image, as the server wants it.
const PREVIEW_SIZE: (u32, u32) = (1200, 630);

/// WebP quality of the preview, 0 to 1.
const PREVIEW_QUALITY: f64 = 0.85;

/// Renders the scene offscreen at [`PREVIEW_SIZE`], the guardian in
/// `pose` if given (the stage gets its own back after), and encodes it
/// with a scratch 2D canvas: `putImageData`, then `toDataURL`.
pub fn preview(pose: Option<&dfl_types::pose::PoseAngles>) -> Option<String> {
    use leptos::wasm_bindgen::{Clamped, JsCast, JsValue};
    use web_sys::{CanvasRenderingContext2d, ImageData};

    let (width, height) = PREVIEW_SIZE;
    let shown = pose.map(|pose| POSE.replace(pose_of(pose)));
    if shown.is_some() {
        update_rig();
    }
    let mut pixels = None;
    with_state(|state| pixels = Some(state.scene.snapshot(width, height)));
    if let Some(shown) = shown {
        POSE.set(shown);
        apply_pose();
    }
    let pixels = pixels?;
    let canvas: HtmlCanvasElement = document().create_element("canvas").ok()?.dyn_into().ok()?;
    canvas.set_width(width);
    canvas.set_height(height);
    let context: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    let image =
        ImageData::new_with_u8_clamped_array_and_sh(Clamped(pixels.as_slice()), width, height)
            .ok()?;
    context.put_image_data(&image, 0.0, 0.0).ok()?;
    let url = canvas
        .to_data_url_with_type_and_encoder_options(
            "image/webp",
            &JsValue::from_f64(PREVIEW_QUALITY),
        )
        .ok()?;
    // A browser that cannot encode WebP answers with a PNG.
    url.strip_prefix("data:image/webp;base64,")
        .map(str::to_owned)
}
