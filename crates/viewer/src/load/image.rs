//! Decoded images and the plates composed from them.

use std::collections::HashMap;

use tgx::{Game, Plate, TexturePlate};

use crate::Error;

/// Dye slot plates are stored at a quarter of their declared size.
const DYESLOT_PLATE_DIVIDER: u32 = 4;
/// Blue of a remapped Destiny 1 gearstack: opaque, below the glow threshold
/// of the gear materials (40 / 255).
const D1_GEARSTACK_BLUE: u8 = 32;

/// An RGBA8 image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    fn empty(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            rgba: vec![0; width as usize * height as usize * 4],
        }
    }

    /// Decodes a PNG or JPEG file.
    ///
    /// # Errors
    /// Bytes that are no image of a supported format.
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let image = image::load_from_memory(bytes)?.into_rgba8();
        Ok(Self {
            width: image.width(),
            height: image.height(),
            rgba: image.into_raw(),
        })
    }

    /// Copies `source` with its top-left corner at `(x, y)`; whatever falls
    /// outside is dropped.
    fn blit(&mut self, source: &Self, x: u32, y: u32) {
        let width = source.width.min(self.width.saturating_sub(x)) as usize * 4;
        let rows = source.height.min(self.height.saturating_sub(y)) as usize;
        for row in 0..rows {
            let from = row * source.width as usize * 4;
            let to = ((y as usize + row) * self.width as usize + x as usize) * 4;
            self.rgba[to..to + width].copy_from_slice(&source.rgba[from..from + width]);
        }
    }
}

/// The plated textures of a geometry. Absent plates fall back to neutral
/// textures at render time.
#[derive(Debug, Clone, Default)]
pub struct Plates {
    pub diffuse: Option<Image>,
    pub normal: Option<Image>,
    pub gearstack: Option<Image>,
    pub dyeslot: Option<Image>,
}

impl Plates {
    /// The plates of `plate_set`, a set of an item of `game`.
    pub(super) fn compose(
        plate_set: &TexturePlate,
        images: &HashMap<String, Image>,
        game: Game,
    ) -> Self {
        let plate = |kind: &str, divider: u32| {
            plate_set
                .plate_set
                .get(kind)
                .map(|plate| compose_plate(plate, divider, images))
        };
        let mut gearstack = plate("gearstack", 1);
        if game == Game::Destiny1 {
            gearstack.iter_mut().for_each(remap_destiny1_gearstack);
        }
        Self {
            diffuse: plate("diffuse", 1),
            normal: plate("normal", 1),
            gearstack,
            dyeslot: plate("dyeslot", DYESLOT_PLATE_DIVIDER),
        }
    }
}

/// Gives a Destiny 1 gearstack (red: dye mask, green: smoothness, blue:
/// opacity, no alpha) the channels of a D2 one: no occlusion in red, the
/// smoothness kept, no glow in blue, and the dye mask in alpha (where D2
/// keeps its dye mask, unworn above 48).
fn remap_destiny1_gearstack(image: &mut Image) {
    for pixel in image.rgba.as_chunks_mut::<4>().0 {
        let [dye_mask, smoothness, ..] = *pixel;
        *pixel = [u8::MAX, smoothness, D1_GEARSTACK_BLUE, dye_mask];
    }
}

/// An empty plate with each placed texture copied in. Missing textures are
/// skipped, like the original.
fn compose_plate(plate: &Plate, divider: u32, images: &HashMap<String, Image>) -> Image {
    let [width, height] = plate.plate_size.map(|s| s / divider);
    let mut out = Image::empty(width, height);
    for placement in &plate.texture_placements {
        if let Some(image) = images.get(&placement.texture_tag_name) {
            out.blit(image, placement.position_x, placement.position_y);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: u32, height: u32, value: u8) -> Image {
        Image {
            width,
            height,
            rgba: vec![value; width as usize * height as usize * 4],
        }
    }

    #[test]
    fn blits_and_clips_at_the_edges() {
        let mut plate = Image::empty(4, 4);
        plate.blit(&solid(2, 2, 9), 1, 1);
        plate.blit(&solid(3, 3, 7), 3, 3);
        let pixel = |x: usize, y: usize| plate.rgba[(y * 4 + x) * 4];
        assert_eq!(
            [pixel(0, 0), pixel(1, 1), pixel(2, 2), pixel(3, 3)],
            [0, 9, 9, 7]
        );
        assert_eq!(pixel(3, 1), 0);
    }

    #[test]
    fn dyeslot_plates_are_a_quarter_size() {
        let plate: TexturePlate = serde_json::from_value(serde_json::json!({
            "plate_set": {
                "diffuse": { "plate_index": 1, "plate_size": [8, 8], "texture_placements": [
                    { "texture_tag_name": "a", "position_x": 4, "position_y": 0, "texture_size_x": 2, "texture_size_y": 2 },
                    { "texture_tag_name": "missing", "position_x": 0, "position_y": 0, "texture_size_x": 2, "texture_size_y": 2 },
                ]},
                "dyeslot": { "plate_index": 1, "plate_size": [8, 8], "texture_placements": [] },
            },
        }))
        .expect("plate set");
        let images = HashMap::from([("a".to_owned(), solid(2, 2, 5))]);
        let plates = Plates::compose(&plate, &images, Game::Destiny2);
        let diffuse = plates.diffuse.expect("diffuse plate");
        assert_eq!((diffuse.width, diffuse.height), (8, 8));
        assert_eq!(diffuse.rgba[4 * 4], 5);
        let dyeslot = plates.dyeslot.expect("dyeslot plate");
        assert_eq!((dyeslot.width, dyeslot.height), (2, 2));
        assert!(plates.normal.is_none());
    }

    #[test]
    fn destiny1_gearstacks_move_the_dye_mask_to_alpha() {
        let plate: TexturePlate = serde_json::from_value(serde_json::json!({
            "plate_set": {
                "gearstack": { "plate_index": 2, "plate_size": [2, 1], "texture_placements": [
                    { "texture_tag_name": "g", "position_x": 0, "position_y": 0, "texture_size_x": 2, "texture_size_y": 1 },
                ]},
            },
        }))
        .expect("plate set");
        // A dyed pixel, then an undyed one; D1 decodes without alpha.
        let images = HashMap::from([(
            "g".to_owned(),
            Image {
                width: 2,
                height: 1,
                rgba: vec![255, 120, 255, 255, 0, 60, 255, 255],
            },
        )]);
        let gearstack = |game| {
            Plates::compose(&plate, &images, game)
                .gearstack
                .expect("gearstack")
                .rgba
        };
        assert_eq!(
            gearstack(Game::Destiny1),
            [255, 120, 32, 255, 255, 60, 32, 0]
        );
        assert_eq!(gearstack(Game::Destiny2), images["g"].rgba);
    }
}
