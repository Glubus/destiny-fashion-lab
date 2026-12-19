//! The dye constant buffer (`cb7`) of the gear shaders.

use super::super::tfx::V4;
use crate::{ARMOR_CHANNELS, MaterialProperties};

/// Vec4 per armor channel at the start of `cb7`: its dye's detail
/// transforms (diffuse, normal) and detail normal remap.
const CHANNEL_CONSTANTS: usize = 3;
/// Vec4 per dye layer in `cb7`: the material properties from the albedo
/// tint to the worn material parameters.
const LAYER_CONSTANTS: usize = 9;
/// Length of `cb7`.
pub const DYE_CONSTANTS: usize = ARMOR_CHANNELS * (CHANNEL_CONSTANTS + 2 * LAYER_CONSTANTS);

/// The dye constant buffer of the gear shaders (`cb7`): per armor channel,
/// its dye's detail transforms and detail normal remap, then per dye layer
/// (armor primary, armor secondary, cloth…) its material properties from
/// the albedo tint on. A channel without a dye is zero.
#[must_use]
pub fn dye_constants(
    dyes: [Option<(&MaterialProperties, V4)>; ARMOR_CHANNELS],
) -> [V4; DYE_CONSTANTS] {
    let mut out = [[0.0; 4]; DYE_CONSTANTS];
    for (channel, dye) in dyes.iter().enumerate() {
        let Some((properties, remap)) = dye else {
            continue;
        };
        let head = channel * CHANNEL_CONSTANTS;
        out[head] = properties.detail_diffuse_transform;
        out[head + 1] = properties.detail_normal_transform;
        out[head + 2] = *remap;
        for layer in 0..2 {
            let base = ARMOR_CHANNELS * CHANNEL_CONSTANTS + (channel * 2 + layer) * LAYER_CONSTANTS;
            for k in 0..LAYER_CONSTANTS {
                let slot = u8::try_from(CHANNEL_CONSTANTS + layer * LAYER_CONSTANTS + k)
                    .expect("dye slots fit a byte");
                out[base + k] = properties.slot(slot).unwrap_or_default();
            }
        }
    }
    out
}
