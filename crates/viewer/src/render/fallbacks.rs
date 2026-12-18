//! What every part of a scene shares: neutral textures standing in for
//! missing ones, the clock, and the lookups and tables given to the scene
//! once.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use three_d::{Context, Mipmap, Texture2D, Wrapping};

use super::dye::SharedAnimations;
use crate::game::GameShared;
use crate::load::Image;
use crate::textures;

/// The iridescence lookup once given: a row per iridescence id, across the
/// view angle; with the rows it knows (bit `id % 32` of word `id / 32`).
/// Shared by every part, so parts loaded before it get it too.
pub(crate) type SharedLookup = Rc<RefCell<Option<(Rc<Texture2D>, [u32; 4])>>>;

/// Neutral textures standing in for missing plates and dye textures
/// (tgxm-loader's `dummy*` textures), and what every part of the scene
/// shares.
pub(super) struct Fallbacks {
    pub(super) black: Rc<Texture2D>,
    pub(super) white: Rc<Texture2D>,
    pub(super) iridescence: SharedLookup,
    pub(super) animations: SharedAnimations,
    pub(super) clock: Rc<Cell<f32>>,
    pub(super) diffuse: Rc<Texture2D>,
    pub(super) normal: Rc<Texture2D>,
    pub(super) dyeslot: Rc<Texture2D>,
    /// The game's materials of gear parts.
    pub(super) game: Rc<GameShared>,
}

/// Solid colors of the missing plates and detail textures, in the game's
/// texture arrays: the same as [`Fallbacks`].
pub(super) const GRAY: [u8; 4] = [127, 127, 127, 255];
pub(super) const FLAT_NORMAL: [u8; 4] = [127, 127, 255, 255];
pub(super) const NO_DYE_SLOT: [u8; 4] = [0, 0, 0, 0];

impl Fallbacks {
    pub(super) fn new(context: &Context) -> Self {
        let solid = |rgba: [u8; 4]| {
            Rc::new(texture(
                context,
                &Image {
                    width: 1,
                    height: 1,
                    rgba: rgba.to_vec(),
                },
                Wrapping::Repeat,
            ))
        };
        Self {
            black: solid([0, 0, 0, 255]),
            white: solid([255, 255, 255, 255]),
            iridescence: SharedLookup::default(),
            animations: SharedAnimations::default(),
            clock: Rc::default(),
            diffuse: solid(GRAY),
            normal: solid(FLAT_NORMAL),
            dyeslot: solid(NO_DYE_SLOT),
            game: Rc::default(),
        }
    }

    /// Gives the iridescence lookup to every part, loaded or to come.
    pub(super) fn set_iridescence(&self, context: &Context, lookup: &Image) {
        let texture = Rc::new(texture(context, lookup, Wrapping::Repeat));
        *self.iridescence.borrow_mut() = Some((texture, known_rows(lookup)));
    }
}

/// `image` as a mipmapped texture.
pub(super) fn texture(context: &Context, image: &Image, wrap: Wrapping) -> Texture2D {
    textures::texture(context, image, wrap, Some(Mipmap::default()))
}

/// Rows of an iridescence lookup (128 rows, one per id) that hold data: a
/// row with pure magenta in it is filler for an id nobody knows.
fn known_rows(image: &Image) -> [u32; 4] {
    let width = image.width as usize;
    let mut rows = [0u32; 4];
    for (row, pixels) in image.rgba.chunks_exact(width * 4).take(128).enumerate() {
        let filler = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[0] > 230 && p[1] < 25 && p[2] > 230);
        if !filler {
            rows[row / 32] |= 1 << (row % 32);
        }
    }
    rows
}
