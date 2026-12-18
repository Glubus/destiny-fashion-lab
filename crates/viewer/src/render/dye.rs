//! The dyes coloring a part: uniforms and detail textures.

use std::{cell::RefCell, rc::Rc};

use tgx::{
    ARMOR_CHANNELS, DYE_CONSTANTS, DyeAnimations, DyeLayer, EffectTable, Layer, MaterialProperties,
    dye_constants,
};
use three_d::{Context, Texture2D, Texture2DArray, Wrapping};

use super::fallbacks::{FLAT_NORMAL, Fallbacks, GRAY, texture};
use crate::load::{Image, LoadedItem};
use crate::textures::{self, Layer as ArrayLayer};

/// Dye layers: primary and secondary of each armor channel.
const LAYERS: usize = ARMOR_CHANNELS * 2;

/// The game's programs of the animated dyes, once given. Shared by every
/// part, so parts loaded before it get it too.
pub(super) type SharedAnimations = Rc<RefCell<DyeAnimations>>;

/// Textures and uniforms of the dyes coloring a part.
pub(crate) struct DyeSet {
    /// The layers as the gear files freeze them.
    layers: [DyeLayer; LAYERS],
    /// The investment hash and material properties of each armor channel's
    /// dye, for its animation.
    dyes: [Option<(u32, MaterialProperties)>; ARMOR_CHANNELS],
    animations: SharedAnimations,
    /// Detail diffuse and normal of each armor channel.
    pub(super) details: [(Rc<Texture2D>, Rc<Texture2D>); ARMOR_CHANNELS],
    /// For the game's shaders (registers t4..t9), when the item has any:
    /// the detail textures as one array, and each channel's detail normal
    /// remap, which the gear files lack.
    game: Option<(Texture2DArray, [[f32; 4]; ARMOR_CHANNELS])>,
}

impl DyeSet {
    /// Each channel's material properties at `time` seconds: the animated
    /// dyes' programs run over their frozen properties.
    fn properties_at(&self, time: f32) -> [Option<MaterialProperties>; ARMOR_CHANNELS] {
        let animations = self.animations.borrow();
        self.dyes.each_ref().map(|dye| {
            dye.as_ref().map(|(hash, properties)| {
                let mut properties = properties.clone();
                if let Some(program) = animations.get(*hash) {
                    program.run(time, &mut properties);
                }
                properties
            })
        })
    }

    /// The layers at `time` seconds.
    pub(super) fn layers_at(&self, time: f32) -> [DyeLayer; LAYERS] {
        let mut layers = self.layers;
        for (channel, properties) in self.properties_at(time).iter().enumerate() {
            if let Some(properties) = properties {
                layers[channel * 2] = properties.layer(Layer::Primary);
                layers[channel * 2 + 1] = properties.layer(Layer::Secondary);
            }
        }
        layers
    }

    /// The dye constant buffer of the game's shaders (`cb7`) at `time`
    /// seconds.
    pub(crate) fn dye_constants(&self, time: f32) -> [[f32; 4]; DYE_CONSTANTS] {
        let properties = self.properties_at(time);
        let remaps = self
            .game
            .as_ref()
            .map_or([[0.0; 4]; ARMOR_CHANNELS], |(_, r)| *r);
        dye_constants(std::array::from_fn(|channel| {
            properties[channel].as_ref().map(|p| (p, remaps[channel]))
        }))
    }

    /// The detail textures as one array, for the game's shaders.
    pub(crate) fn detail_array(&self) -> Option<&Texture2DArray> {
        self.game.as_ref().map(|(array, _)| array)
    }

    /// Whether a dye of the set is animated.
    pub(crate) fn animated(&self) -> bool {
        let animations = self.animations.borrow();
        self.dyes
            .iter()
            .flatten()
            .any(|(hash, _)| animations.get(*hash).is_some())
    }
}

/// Uniforms and detail textures for resolved dyes. `textures` holds the
/// images the dyes name: the item for its own dyes, the shader otherwise;
/// dyes falling back to the item's look there too. With `effects`, what
/// the game's shaders need as well.
pub(super) fn dye_set(
    context: &Context,
    fallbacks: &Fallbacks,
    item: &LoadedItem,
    resolved: [Option<&tgx::Dye>; ARMOR_CHANNELS],
    textures: &LoadedItem,
    effects: Option<&EffectTable>,
) -> DyeSet {
    let mut layers = [DyeLayer::default(); LAYERS];
    for (channel, dye) in resolved.iter().enumerate() {
        if let Some(dye) = dye {
            layers[channel * 2] = dye.material_properties.layer(Layer::Primary);
            layers[channel * 2 + 1] = dye.material_properties.layer(Layer::Secondary);
        }
    }
    let dyes = resolved.map(|dye| dye.map(|d| (d.investment_hash, d.material_properties.clone())));
    let image = |name: Option<&str>| {
        name.and_then(|n| textures.images.get(n).or_else(|| item.images.get(n)))
    };
    // Detail diffuse and normal images of each channel.
    let images = resolved.map(|dye| {
        let names = dye.map(|d| &d.textures);
        (
            image(
                names
                    .and_then(|t| t.diffuse.as_ref())
                    .map(|t| t.name.as_str()),
            ),
            image(
                names
                    .and_then(|t| t.normal.as_ref())
                    .map(|t| t.name.as_str()),
            ),
        )
    });
    let upload = |image: Option<&Image>, fallback: &Rc<Texture2D>| {
        image.map_or_else(
            || fallback.clone(),
            |image| Rc::new(texture(context, image, Wrapping::Repeat)),
        )
    };
    let details = images.map(|(diffuse, normal)| {
        (
            upload(diffuse, &fallbacks.diffuse),
            upload(normal, &fallbacks.normal),
        )
    });
    let game = effects.map(|table| {
        let layers: Vec<_> = images
            .iter()
            .flat_map(|&(diffuse, normal)| {
                [
                    ArrayLayer::or_solid(diffuse, GRAY),
                    ArrayLayer::or_solid(normal, FLAT_NORMAL),
                ]
            })
            .collect();
        let remaps = resolved
            .map(|dye| dye.map_or([0.0; 4], |d| table.detail_normal_remap(d.investment_hash)));
        (
            textures::texture_array(context, &layers, Wrapping::Repeat),
            remaps,
        )
    });
    DyeSet {
        layers,
        dyes,
        animations: fallbacks.animations.clone(),
        details,
        game,
    }
}
