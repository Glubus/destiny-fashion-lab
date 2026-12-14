//! The dye palette and the color families of a shader.
//!
//! The palette is the albedo tint of each armor channel's primary and
//! secondary layer, read from the shader's gear file. The families are the
//! two that weigh most in those tints, plus the one its icon is mostly in.

use std::collections::BTreeMap;

use dfl_types::catalog::{DyePalette, ShaderColor};
use serde_json::Value;

use super::color::chromatic_family;

/// Weight of each armor channel (plate, cloth, suit) in the families.
const CHANNEL_WEIGHT: [f32; 3] = [0.45, 0.30, 0.25];
/// Weight of the primary and secondary layer of a channel.
const LAYER_WEIGHT: [f32; 2] = [0.6, 0.4];
/// A dye family needs at least this score.
const MIN_SCORE: f32 = 0.15;
/// How many dye families a shader gets (the icon adds one).
const DYE_FAMILIES: usize = 2;

/// Tints with less chroma than this, or no channel above [`MIN_VALUE`],
/// have no hue.
const MIN_CHROMA: f32 = 0.12;
const MIN_VALUE: f32 = 0.12;
/// Lightness below which an achromatic tint is black, above which white.
const BLACK_BELOW: f32 = 0.2;
const WHITE_ABOVE: f32 = 0.7;

/// What a shader's gear file and icon say of its colors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaderColors {
    /// The color families: the dyes' (heaviest first), then the icon's when
    /// the dyes do not have it.
    pub colors: Vec<ShaderColor>,
    /// The dye tints; `None` when the gear file does not have a dye for
    /// each of the three channels.
    pub palette: Option<DyePalette>,
}

/// The colors of a shader from its gear file (`None` when it has none or
/// could not be had), its `dye_slots` (dye investment hash → channel, as
/// stored) and the family of its icon (`None` when it has none).
#[must_use]
pub fn shader_colors(
    gear: Option<&tgx::Gear>,
    dye_slots: &Value,
    icon: Option<ShaderColor>,
) -> ShaderColors {
    let channels: BTreeMap<String, u32> =
        serde_json::from_value(dye_slots.clone()).unwrap_or_default();
    // The first dye of each channel; a channel past the third is not armor's.
    let mut tints: [Option<[[f32; 3]; 2]>; 3] = [None; 3];
    for dye in gear.iter().flat_map(|gear| &gear.custom_dyes) {
        let Some(channel) = channels
            .get(&dye.investment_hash.to_string())
            .and_then(|channel| usize::try_from(*channel).ok())
            .filter(|channel| *channel < tints.len())
        else {
            continue;
        };
        let material = &dye.material_properties;
        tints[channel].get_or_insert([
            srgb(material.primary_albedo_tint),
            srgb(material.secondary_albedo_tint),
        ]);
    }

    let mut scores = [0.0_f32; ShaderColor::ALL.len()];
    for (channel, layers) in tints.iter().enumerate() {
        for (layer, tint) in layers.iter().flatten().enumerate() {
            scores[family(*tint) as usize] += CHANNEL_WEIGHT[channel] * LAYER_WEIGHT[layer];
        }
    }
    let mut ranked: Vec<(ShaderColor, f32)> = ShaderColor::ALL
        .into_iter()
        .map(|color| (color, scores[color as usize]))
        .filter(|(_, score)| *score >= MIN_SCORE)
        .collect();
    // Stable: ties keep the picker's order.
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut colors: Vec<ShaderColor> = ranked
        .into_iter()
        .take(DYE_FAMILIES)
        .map(|(color, _)| color)
        .collect();
    if let Some(icon) = icon
        && !colors.contains(&icon)
    {
        colors.push(icon);
    }

    let palette = match tints {
        [Some(plate), Some(cloth), Some(suit)] => Some(DyePalette {
            plate: plate.map(hex),
            cloth: cloth.map(hex),
            suit: suit.map(hex),
        }),
        _ => None,
    };
    ShaderColors { colors, palette }
}

/// The sRGB color (0 to 1) of a linear tint, its alpha dropped.
fn srgb(tint: [f32; 4]) -> [f32; 3] {
    let encode = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.003_130_8 {
            12.92 * c
        } else {
            (1.055 * c.powf(1.0 / 2.4) - 0.055).min(1.0)
        }
    };
    [encode(tint[0]), encode(tint[1]), encode(tint[2])]
}

/// `#rrggbb` of an sRGB color.
fn hex([r, g, b]: [f32; 3]) -> String {
    let byte = |c: f32| (c * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b))
}

/// The family of an sRGB tint.
fn family([r, g, b]: [f32; 3]) -> ShaderColor {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let chroma = max - min;
    let light = f32::midpoint(max, min);
    if chroma < MIN_CHROMA || max < MIN_VALUE {
        if light < BLACK_BELOW {
            ShaderColor::Black
        } else if light > WHITE_ABOVE {
            ShaderColor::White
        } else {
            ShaderColor::Gray
        }
    } else {
        chromatic_family(r, g, b, max, chroma, light)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The linear value that encodes to the sRGB byte `byte`.
    fn linear(byte: f32) -> f32 {
        let c = byte / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    fn tint(rgb: [f32; 3]) -> Value {
        json!([linear(rgb[0]), linear(rgb[1]), linear(rgb[2]), 1.0])
    }

    /// A gear file whose dye `100 + n` has these `[primary, secondary]`
    /// sRGB byte tints.
    fn gear(dyes: &[[[f32; 3]; 2]]) -> tgx::Gear {
        let custom: Vec<Value> = dyes
            .iter()
            .enumerate()
            .map(|(n, [primary, secondary])| {
                json!({
                    "investment_hash": 100 + n,
                    "slot_type_index": n,
                    "material_properties": {
                        "primary_albedo_tint": tint(*primary),
                        "secondary_albedo_tint": tint(*secondary),
                    },
                })
            })
            .collect();
        serde_json::from_value(json!({ "custom_dyes": custom })).expect("a gear file")
    }

    /// Dye `100 + n` is channel `n`.
    fn slots() -> Value {
        json!({ "100": 0, "101": 1, "102": 2 })
    }

    const RED: [f32; 3] = [200.0, 20.0, 20.0];
    const BLACK: [f32; 3] = [15.0, 15.0, 15.0];

    #[test]
    fn a_tint_is_converted_to_srgb() {
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
        assert!(near(
            srgb([0.0, 1.0, 0.002, 1.0]),
            [0.0, 1.0, 12.92 * 0.002]
        ));
        // Clamped, alpha dropped.
        assert!(near(srgb([-1.0, 2.0, 0.0, 0.0]), [0.0, 1.0, 0.0]));
        let mid = srgb([0.214_041_14, 0.0, 0.0, 1.0])[0];
        assert!((mid - 0.5).abs() < 1e-4, "{mid}");
        assert_eq!(hex([1.0, 0.5, 0.0]), "#ff8000");
    }

    #[test]
    fn a_red_and_black_shader_is_red_and_black() {
        // Red: .27 + .12 + .15, black the rest.
        let gear = gear(&[[RED, BLACK], [BLACK, RED], [RED, BLACK]]);
        let colors = shader_colors(Some(&gear), &slots(), None);
        assert_eq!(colors.colors, [ShaderColor::Red, ShaderColor::Black]);
        let palette = colors.palette.expect("all three channels have a dye");
        assert_eq!(palette.plate, ["#c81414", "#0f0f0f"]);
        assert_eq!(palette.cloth, ["#0f0f0f", "#c81414"]);
        assert_eq!(palette.suit, ["#c81414", "#0f0f0f"]);
    }

    #[test]
    fn the_icon_family_comes_after_the_dye_families() {
        let gear = gear(&[[RED, RED], [RED, RED], [RED, RED]]);
        let colors = shader_colors(Some(&gear), &slots(), Some(ShaderColor::Blue));
        assert_eq!(colors.colors, [ShaderColor::Red, ShaderColor::Blue]);
        // Not twice.
        let colors = shader_colors(Some(&gear), &slots(), Some(ShaderColor::Red));
        assert_eq!(colors.colors, [ShaderColor::Red]);
    }

    #[test]
    fn only_the_two_heaviest_families_with_enough_weight_count() {
        let green = [30.0, 190.0, 60.0];
        let blue = [40.0, 80.0, 220.0];
        // Red .42, blue .22, black .18, green .18: red and blue.
        let heavy = gear(&[[RED, BLACK], [green, blue], [RED, blue]]);
        let colors = shader_colors(Some(&heavy), &slots(), None);
        assert_eq!(colors.colors, [ShaderColor::Red, ShaderColor::Blue]);
        // Orange weighs .12, under the threshold.
        let orange = [240.0, 130.0, 30.0];
        let light = gear(&[[RED, RED], [RED, orange], [RED, RED]]);
        let colors = shader_colors(Some(&light), &slots(), None);
        assert_eq!(colors.colors, [ShaderColor::Red]);
    }

    #[test]
    fn channels_past_the_armor_ones_are_ignored() {
        let gear = gear(&[[BLACK, BLACK], [BLACK, BLACK], [BLACK, BLACK], [RED, RED]]);
        let slots = json!({ "100": 0, "101": 1, "102": 2, "103": 3, "999": 0 });
        let colors = shader_colors(Some(&gear), &slots, None);
        assert_eq!(colors.colors, [ShaderColor::Black]);
    }

    #[test]
    fn missing_tints_leave_the_icon_family_only() {
        let icon = Some(ShaderColor::Pink);
        let none = shader_colors(None, &slots(), icon);
        assert_eq!(none.colors, [ShaderColor::Pink]);
        assert_eq!(none.palette, None);
        // A gear file whose dyes are not the shader's.
        let one = gear(&[[RED, RED]]);
        let unrelated = shader_colors(Some(&one), &json!({ "7": 0 }), icon);
        assert_eq!(unrelated.colors, [ShaderColor::Pink]);
        assert!(shader_colors(None, &json!({}), None).colors.is_empty());
        // One channel only: families, but no palette.
        let partial = shader_colors(Some(&one), &slots(), None);
        assert_eq!(partial.colors, [ShaderColor::Red]);
        assert_eq!(partial.palette, None);
    }

    #[test]
    fn tints_without_a_hue_are_black_gray_or_white() {
        assert_eq!(family([0.1; 3]), ShaderColor::Black);
        assert_eq!(family([0.5; 3]), ShaderColor::Gray);
        assert_eq!(family([0.9; 3]), ShaderColor::White);
        // Dark and tinted: no hue below the value floor.
        assert_eq!(family([0.1, 0.0, 0.0]), ShaderColor::Black);
        assert_eq!(family([1.0, 0.65, 0.65]), ShaderColor::Pink);
        assert_eq!(family([0.5, 0.35, 0.15]), ShaderColor::Brown);
    }
}
