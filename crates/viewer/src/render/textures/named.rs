//! Textures an item names by file: those of plate-less parts, hologram
//! glyphs and replaced glows.

use std::{collections::HashMap, rc::Rc};

use tgx::Part;
use three_d::{Context, Texture2D, Wrapping};

use super::fallbacks::{Fallbacks, texture};
use super::plates::PlateTextures;
use crate::load::LoadedItem;
use crate::render::materials::shading::Shading;

/// The texture of `item` named `name`, uploaded once through `named`.
pub(crate) fn named_upload(
    context: &Context,
    item: &LoadedItem,
    named: &mut HashMap<String, Rc<Texture2D>>,
    name: &str,
) -> Option<Rc<Texture2D>> {
    if let Some(texture) = named.get(name) {
        return Some(texture.clone());
    }
    let texture = Rc::new(texture(context, &*item.image(name)?, Wrapping::Repeat));
    named.insert(name.to_owned(), texture.clone());
    Some(texture)
}

/// Picks a part's base texture among its named ones: detail textures,
/// tiled over the base, are left out.
fn named_texture<'a>(names: &'a [String], suffixes: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find(|name| !name.contains("detail") && suffixes.iter().any(|s| name.ends_with(s)))
        .map(String::as_str)
}

/// The textures of a plate-less part, `None` when it names no diffuse
/// texture we have (nothing to draw). Uploads are shared through `named`.
pub(crate) fn static_textures(
    context: &Context,
    fallbacks: &Fallbacks,
    part: &Part,
    item: &LoadedItem,
    named: &mut HashMap<String, Rc<Texture2D>>,
) -> Option<Rc<PlateTextures>> {
    let mut upload = |suffixes: &[&str]| -> Option<Rc<Texture2D>> {
        let name = named_texture(&part.static_textures, suffixes)?;
        named_upload(context, item, named, name)
    };
    Some(Rc::new(PlateTextures {
        diffuse: upload(&["_dif", "_diffuse"])?,
        normal: upload(&["_norm", "_normal"]).unwrap_or_else(|| fallbacks.normal.clone()),
        // Metalness, roughness, cavity: no metal, mid roughness, no cavity.
        gearstack: upload(&["_mrc"]).unwrap_or_else(|| fallbacks.diffuse.clone()),
        dyeslot: fallbacks.dyeslot.clone(),
    }))
}

/// Textures replacing the glow of a transparent part that names one: the
/// original's `destiny2AllowedTransparentTextures`. Without one, a part
/// naming warp maps is a distortion card (Chromacloak Crest), invisible as
/// a plain glow.
const GLOW_TEXTURES: [&str; 13] = [
    "_hud_",
    "tech_square",
    "star_wisp_plate",
    "flash_star_streaked",
    "rasputin_firewall",
    "cabal_carrier_shield_energy_a",
    "energy_vertical",
    "raputin_nn_tiling_plex_01_lines",
    "vfx_vex_evileye_illum",
    "stasis_cymatics_blast_pattern_illum",
    "ghost_preorder_dif",
    "ghost_fotc_eye_decal_iris_wipe",
    "player_ship_illum_dif",
];

/// Whether `part` is a distortion card: a transparent part warping what is
/// behind it (Chromacloak Crest's shimmer), which names warp maps. It shows
/// nothing of its own, and drawn as a glow it would be an opaque-looking
/// sheet.
pub(crate) fn is_distortion(part: &Part) -> bool {
    matches!(Shading::of(part), Shading::Emissive { .. })
        && part
            .static_textures
            .iter()
            .any(|name| name.contains("warp"))
        && !part
            .static_textures
            .iter()
            .any(|name| GLOW_TEXTURES.iter().any(|glow| name.contains(glow)))
}

/// The textures a plated part draws besides its plates.
pub(crate) struct Patterns {
    /// See [`GearMaterial::glyphs`].
    pub(crate) glyphs: Rc<Texture2D>,
    /// See [`GearMaterial::glow_mask`].
    pub(crate) glow_mask: Rc<Texture2D>,
    pub(crate) glow_override: bool,
}

impl Patterns {
    /// Neither glyphs nor a replaced glow: black and white.
    pub(crate) fn plain(fallbacks: &Fallbacks) -> Self {
        Self {
            glyphs: fallbacks.black.clone(),
            glow_mask: fallbacks.white.clone(),
            glow_override: false,
        }
    }
}

/// The glyph pattern a hologram sheet part names (its diffuse-like static
/// texture), or the texture replacing the glow of a transparent part with
/// the noise it names to streak it; black and white for any other part.
pub(crate) fn part_patterns(
    context: &Context,
    fallbacks: &Fallbacks,
    part: &Part,
    item: &LoadedItem,
    named: &mut HashMap<String, Rc<Texture2D>>,
) -> Patterns {
    let mut upload = |name: &str| named_upload(context, item, named, name);
    let find = |patterns: &[&str]| {
        part.static_textures
            .iter()
            .find(|name| patterns.iter().any(|pattern| name.contains(pattern)))
    };
    let plain = || Patterns::plain(fallbacks);
    match Shading::of(part) {
        Shading::Hologram => named_texture(&part.static_textures, &["_dif", "_diffuse"])
            .and_then(&mut upload)
            .map_or_else(plain, |glyphs| Patterns { glyphs, ..plain() }),
        Shading::Emissive { .. } => match find(&GLOW_TEXTURES).and_then(|name| upload(name)) {
            Some(glyphs) => Patterns {
                glyphs,
                glow_mask: find(&["_noise_"])
                    .and_then(|name| upload(name))
                    .unwrap_or_else(|| fallbacks.white.clone()),
                glow_override: true,
            },
            None => plain(),
        },
        _ => plain(),
    }
}
