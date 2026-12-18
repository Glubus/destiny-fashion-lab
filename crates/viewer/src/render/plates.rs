//! The plated textures of a geometry.

use std::rc::Rc;

use three_d::{Context, Texture2D, Texture2DArray, Wrapping};

use super::fallbacks::{FLAT_NORMAL, Fallbacks, GRAY, NO_DYE_SLOT, texture};
use crate::load::{Image, Plates};
use crate::textures::{self, Layer as ArrayLayer};

/// The plated textures of a geometry.
pub(super) struct PlateTextures {
    pub(super) diffuse: Rc<Texture2D>,
    pub(super) normal: Rc<Texture2D>,
    pub(super) gearstack: Rc<Texture2D>,
    pub(super) dyeslot: Rc<Texture2D>,
}

/// The plates of a geometry as one texture array (registers t0..t3 of the
/// game's shaders), the missing ones neutral.
pub(super) fn plate_array(context: &Context, plates: &Plates) -> Texture2DArray {
    textures::texture_array(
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

pub(super) fn plate_textures(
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
