//! The plated textures of a geometry.

use std::rc::Rc;

use three_d::{Context, Texture2D, Texture2DArray, Wrapping};

use super::array::{self, Layer as ArrayLayer};
use super::fallbacks::{FLAT_NORMAL, Fallbacks, GRAY, NO_DYE_SLOT, texture};
use crate::load::{Image, Plates};

/// The plated textures of a geometry.
pub(crate) struct PlateTextures {
    pub(crate) diffuse: Rc<Texture2D>,
    pub(crate) normal: Rc<Texture2D>,
    pub(crate) gearstack: Rc<Texture2D>,
    pub(crate) dyeslot: Rc<Texture2D>,
}

/// The plates of a geometry as one texture array (registers t0..t3 of the
/// game's shaders), the missing ones neutral.
pub(crate) fn plate_array(context: &Context, plates: &Plates) -> Texture2DArray {
    array::texture_array(
        context,
        &[
            ArrayLayer::or_solid(plates.diffuse.as_ref(), GRAY),
            ArrayLayer::or_solid(plates.normal.as_ref(), FLAT_NORMAL),
            ArrayLayer::or_solid(plates.gearstack.as_ref(), GRAY),
            ArrayLayer::or_solid(plates.dyeslot.as_ref(), NO_DYE_SLOT),
        ],
        Wrapping::ClampToEdge,
    )
}

pub(crate) fn plate_textures(
    context: &Context,
    fallbacks: &Fallbacks,
    plates: &Plates,
) -> PlateTextures {
    let plate = |image: &Option<Image>, fallback: &Rc<Texture2D>| {
        image.as_ref().map_or_else(
            || fallback.clone(),
            |image| Rc::new(texture(context, image, Wrapping::ClampToEdge)),
        )
    };
    PlateTextures {
        diffuse: plate(&plates.diffuse, &fallbacks.diffuse),
        normal: plate(&plates.normal, &fallbacks.normal),
        gearstack: plate(&plates.gearstack, &fallbacks.diffuse),
        dyeslot: plate(&plates.dyeslot, &fallbacks.dyeslot),
    }
}
