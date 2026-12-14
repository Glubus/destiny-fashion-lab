//! Images to GPU textures. The pixels go up as decoded, first row at
//! `v = 0` as the original's `flipY = false` textures, with no copy on the
//! way; a texture array's layers of another size are resampled by the GPU
//! itself (bilinear, as it filters the original), not on the CPU.

use three_d::context::{
    HasContext, PixelUnpackData, RGBA, RGBA8, TEXTURE_2D, TEXTURE_2D_ARRAY, UNSIGNED_BYTE,
};
use three_d::{
    Camera, ClearState, ColorTexture, Context, Cull, DepthTest, DepthTexture, Effect,
    EffectMaterialId, Interpolation, Light, Mipmap, Program, RenderStates, Texture2D,
    Texture2DArray, Viewer, Viewport, Wrapping, WriteMask,
};

use crate::load::Image;

/// Largest side of a layer of the engine's texture arrays.
const MAX_ARRAY_SIDE: u32 = 2048;
/// Custom shader id, next to the studio's and the occlusion's.
const RESAMPLE_ID: u16 = 0x0130;

/// `image` as a texture, mipmapped when `mipmap` is set.
pub(crate) fn texture(
    context: &Context,
    image: &Image,
    wrap: Wrapping,
    mipmap: Option<Mipmap>,
) -> Texture2D {
    let (width, height) = (side(image.width), side(image.height));
    // SAFETY: three-d runs the callback with the new texture bound to
    // `TEXTURE_2D`; it gets the storage three-d's own `new_empty` gives,
    // then `width × height` RGBA8 pixels, which `image.rgba` holds.
    unsafe {
        Texture2D::new_unchecked::<[u8; 4]>(
            context,
            image.width,
            image.height,
            Interpolation::Linear,
            Interpolation::Linear,
            mipmap,
            wrap,
            wrap,
            |texture| {
                context.tex_storage_2d(
                    TEXTURE_2D,
                    levels(texture.number_of_mip_maps()),
                    RGBA8,
                    width,
                    height,
                );
                context.tex_sub_image_2d(
                    TEXTURE_2D,
                    0,
                    0,
                    0,
                    width,
                    height,
                    RGBA,
                    UNSIGNED_BYTE,
                    PixelUnpackData::Slice(Some(&image.rgba)),
                );
            },
        )
    }
}

/// A layer of an engine texture array: an image, or a solid color where
/// the image is missing.
pub(crate) enum Layer<'a> {
    Image(&'a Image),
    Solid([u8; 4]),
}

impl<'a> Layer<'a> {
    /// `image`, or `solid` where it is missing.
    pub(crate) fn or_solid(image: Option<&'a Image>, solid: [u8; 4]) -> Self {
        image.map_or(Self::Solid(solid), Self::Image)
    }
}

/// The layers as one mipmapped texture array, each at the largest side
/// among them, at most [`MAX_ARRAY_SIDE`]. The images of that size go up
/// as they are; the GPU clears the solid layers and resamples the others.
pub(crate) fn texture_array(
    context: &Context,
    layers: &[Layer<'_>],
    wrap: Wrapping,
) -> Texture2DArray {
    let largest = |f: fn(&Image) -> u32| {
        layers
            .iter()
            .filter_map(|layer| match layer {
                Layer::Image(image) => Some(f(image)),
                Layer::Solid(_) => None,
            })
            .max()
            .unwrap_or(1)
            .clamp(1, MAX_ARRAY_SIDE)
    };
    let (width, height) = (largest(|i| i.width), largest(|i| i.height));
    let fits = |layer: &Layer<'_>| matches!(layer, Layer::Image(image) if image.width == width && image.height == height);
    let depth = u32::try_from(layers.len()).expect("a few layers");
    // SAFETY: three-d runs the callback with the new array bound to
    // `TEXTURE_2D_ARRAY`; it gets the storage three-d's own `new_empty`
    // gives, then each fitting layer its `width × height` RGBA8 pixels,
    // which the image holds.
    let array = unsafe {
        Texture2DArray::new_unchecked::<[u8; 4]>(
            context,
            width,
            height,
            depth,
            Interpolation::Linear,
            Interpolation::Linear,
            Some(Mipmap::default()),
            wrap,
            wrap,
            |array| {
                let (w, h) = (side(width), side(height));
                context.tex_storage_3d(
                    TEXTURE_2D_ARRAY,
                    levels(array.number_of_mip_maps()),
                    RGBA8,
                    w,
                    h,
                    side(depth),
                );
                for (index, layer) in layers.iter().enumerate() {
                    if let Layer::Image(image) = layer
                        && fits(layer)
                    {
                        context.tex_sub_image_3d(
                            TEXTURE_2D_ARRAY,
                            0,
                            0,
                            0,
                            side(u32::try_from(index).expect("a few layers")),
                            w,
                            h,
                            1,
                            RGBA,
                            UNSIGNED_BYTE,
                            PixelUnpackData::Slice(Some(&image.rgba)),
                        );
                    }
                }
            },
        )
    };
    // The rest drawn on the GPU at the first level; the mipmaps are made
    // again after the last.
    let drawn: Vec<u32> = (0..depth)
        .filter(|&index| !fits(&layers[index as usize]))
        .collect();
    let camera = Camera::new_2d(Viewport::new_at_origo(width, height));
    for (n, &index) in drawn.iter().enumerate() {
        let last = n + 1 == drawn.len();
        let layer = [index];
        let target = array.as_color_target(&layer, (!last).then_some(0));
        match &layers[index as usize] {
            Layer::Solid(color) => {
                let [r, g, b, a] = color.map(|c| f32::from(c) / 255.0);
                target.clear(ClearState::color(r, g, b, a));
                if last {
                    // A clear leaves the mipmaps; an empty write makes them.
                    target
                        .write::<std::convert::Infallible>(|| Ok(()))
                        .expect("nothing to fail");
                }
            }
            Layer::Image(image) => {
                let source = texture(context, image, Wrapping::ClampToEdge, None);
                target.apply_screen_effect(&Resample { source: &source }, &camera, &[], None, None);
            }
        }
    }
    array
}

/// A texture side as GL takes it; textures are far below `i32::MAX`.
fn side(n: u32) -> i32 {
    i32::try_from(n).expect("a texture side")
}

/// Mipmap levels as GL takes them.
fn levels(n: u32) -> i32 {
    i32::try_from(n).expect("a few mipmap levels")
}

/// Draws `source` over the whole target, filtered by the GPU.
struct Resample<'a> {
    source: &'a Texture2D,
}

impl Effect for Resample<'_> {
    fn fragment_shader_source(
        &self,
        _lights: &[&dyn Light],
        _color_texture: Option<ColorTexture>,
        _depth_texture: Option<DepthTexture>,
    ) -> String {
        // High precision: the default for a 2D sampler, low, may round the
        // bytes off.
        "uniform highp sampler2D source;
in vec2 uvs;
layout (location = 0) out vec4 outColor;
void main()
{
    outColor = texture(source, uvs);
}"
        .to_owned()
    }

    fn id(
        &self,
        _color_texture: Option<ColorTexture>,
        _depth_texture: Option<DepthTexture>,
    ) -> EffectMaterialId {
        EffectMaterialId(RESAMPLE_ID)
    }

    fn use_uniforms(
        &self,
        program: &Program,
        _viewer: &dyn Viewer,
        _lights: &[&dyn Light],
        _color_texture: Option<ColorTexture>,
        _depth_texture: Option<DepthTexture>,
    ) {
        program.use_texture("source", self.source);
    }

    fn render_states(&self) -> RenderStates {
        RenderStates {
            write_mask: WriteMask::COLOR,
            depth_test: DepthTest::Always,
            cull: Cull::None,
            ..Default::default()
        }
    }
}
