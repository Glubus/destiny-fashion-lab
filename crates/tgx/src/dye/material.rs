//! Dye layers: the shader inputs of a dye (port of
//! `buildDestiny2MaterialProperties`).

use serde::Deserialize;

/// All-zero detail transforms mark animated details; the original draws
/// them static at this scale.
const ANIMATED_DETAIL_TRANSFORM: [f32; 4] = [1.5, 1.5, 0.0, 0.0];

/// The `material_properties` of a dye: a primary and a secondary layer.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
#[expect(missing_docs, reason = "fields mirror the gear file, see `DyeLayer`")]
pub struct MaterialProperties {
    pub detail_diffuse_transform: [f32; 4],
    pub detail_normal_transform: [f32; 4],
    pub primary_albedo_tint: [f32; 4],
    pub primary_emissive_tint_color_and_intensity_bias: [f32; 4],
    pub primary_material_params: [f32; 4],
    pub primary_material_advanced_params: [f32; 4],
    pub primary_roughness_remap: [f32; 4],
    pub primary_wear_remap: [f32; 4],
    pub primary_worn_albedo_tint: [f32; 4],
    pub primary_worn_roughness_remap: [f32; 4],
    pub primary_worn_material_parameters: [f32; 4],
    pub secondary_albedo_tint: [f32; 4],
    pub secondary_emissive_tint_color_and_intensity_bias: [f32; 4],
    pub secondary_material_params: [f32; 4],
    pub secondary_material_advanced_params: [f32; 4],
    pub secondary_roughness_remap: [f32; 4],
    pub secondary_wear_remap: [f32; 4],
    pub secondary_worn_albedo_tint: [f32; 4],
    pub secondary_worn_roughness_remap: [f32; 4],
    pub secondary_worn_material_parameters: [f32; 4],
}

/// Primary or secondary layer of a dye.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Layer {
    /// The `primary_*` properties.
    Primary,
    /// The `secondary_*` properties.
    Secondary,
}

/// The shader inputs of one dye layer (the `Material` struct of the D2
/// gear shader).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DyeLayer {
    /// Scale xy, offset zw of the detail diffuse texture over `uv2`.
    pub detail_diffuse_transform: [f32; 4],
    /// Scale xy, offset zw of the detail normal map over `uv2`.
    pub detail_normal_transform: [f32; 4],
    /// Albedo tint.
    pub color: [f32; 3],
    /// Diffuse blend, normal blend, roughness blend, metalness.
    pub params: [f32; 4],
    /// Iridescence id, fuzz, transmission, unused.
    pub advanced_params: [f32; 4],
    /// Emissive tint.
    pub emissive_color: [f32; 3],
    /// Remap of the wear mask.
    pub wear_remap: [f32; 4],
    /// Albedo tint where worn.
    pub worn_color: [f32; 3],
    /// Worn diffuse blend, normal blend, roughness blend, metalness.
    pub worn_params: [f32; 4],
    /// Remap of the roughness.
    pub roughness_remap: [f32; 4],
    /// Remap of the roughness where worn.
    pub worn_roughness_remap: [f32; 4],
}

impl Default for DyeLayer {
    /// `makeDefaultMaterialStruct`: white, identity remaps.
    fn default() -> Self {
        const IDENTITY_REMAP: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
        Self {
            detail_diffuse_transform: [0.0; 4],
            detail_normal_transform: [0.0; 4],
            color: [1.0; 3],
            params: [0.0; 4],
            advanced_params: [0.0; 4],
            emissive_color: [0.0; 3],
            wear_remap: IDENTITY_REMAP,
            worn_color: [1.0; 3],
            worn_params: [0.0; 4],
            roughness_remap: IDENTITY_REMAP,
            worn_roughness_remap: IDENTITY_REMAP,
        }
    }
}

/// The properties by index of the game's dye constant buffer, the gear
/// file's order; index 2 (the detail normal remap) is not in the gear file.
macro_rules! slots {
    ($($index:literal => $field:ident),* $(,)?) => {
        /// The property at `index` of the game's dye constant buffer, the
        /// gear file's order: what an animated dye's bytecode writes (see
        /// [`super::DyeAnimations`]). `None` for the detail normal remap
        /// (index 2), which the gear file lacks, and past the last.
        pub fn slot_mut(&mut self, index: u8) -> Option<&mut [f32; 4]> {
            Some(match index {
                $($index => &mut self.$field,)*
                _ => return None,
            })
        }

        /// The property at `index`, as [`Self::slot_mut`] finds it.
        #[must_use]
        pub fn slot(&self, index: u8) -> Option<[f32; 4]> {
            Some(match index {
                $($index => self.$field,)*
                _ => return None,
            })
        }
    };
}

impl MaterialProperties {
    slots! {
        0 => detail_diffuse_transform,
        1 => detail_normal_transform,
        3 => primary_albedo_tint,
        4 => primary_emissive_tint_color_and_intensity_bias,
        5 => primary_material_params,
        6 => primary_material_advanced_params,
        7 => primary_roughness_remap,
        8 => primary_worn_albedo_tint,
        9 => primary_wear_remap,
        10 => primary_worn_roughness_remap,
        11 => primary_worn_material_parameters,
        12 => secondary_albedo_tint,
        13 => secondary_emissive_tint_color_and_intensity_bias,
        14 => secondary_material_params,
        15 => secondary_material_advanced_params,
        16 => secondary_roughness_remap,
        17 => secondary_worn_albedo_tint,
        18 => secondary_wear_remap,
        19 => secondary_worn_roughness_remap,
        20 => secondary_worn_material_parameters,
    }

    /// The shader inputs of `layer`.
    #[must_use]
    pub fn layer(&self, layer: Layer) -> DyeLayer {
        let p = self;
        let pick = |primary: [f32; 4], secondary: [f32; 4]| match layer {
            Layer::Primary => primary,
            Layer::Secondary => secondary,
        };
        DyeLayer {
            detail_diffuse_transform: detail_transform(p.detail_diffuse_transform),
            detail_normal_transform: detail_transform(p.detail_normal_transform),
            color: rgb(pick(p.primary_albedo_tint, p.secondary_albedo_tint)),
            params: pick(p.primary_material_params, p.secondary_material_params),
            advanced_params: pick(
                p.primary_material_advanced_params,
                p.secondary_material_advanced_params,
            ),
            emissive_color: rgb(pick(
                p.primary_emissive_tint_color_and_intensity_bias,
                p.secondary_emissive_tint_color_and_intensity_bias,
            )),
            wear_remap: pick(p.primary_wear_remap, p.secondary_wear_remap),
            worn_color: rgb(pick(
                p.primary_worn_albedo_tint,
                p.secondary_worn_albedo_tint,
            )),
            worn_params: pick(
                p.primary_worn_material_parameters,
                p.secondary_worn_material_parameters,
            ),
            roughness_remap: pick(p.primary_roughness_remap, p.secondary_roughness_remap),
            worn_roughness_remap: pick(
                p.primary_worn_roughness_remap,
                p.secondary_worn_roughness_remap,
            ),
        }
    }
}

/// `transform`, or the static scale for animated details.
fn detail_transform(transform: [f32; 4]) -> [f32; 4] {
    if transform.iter().all(|&v| v == 0.0) {
        ANIMATED_DETAIL_TRANSFORM
    } else {
        transform
    }
}

fn rgb([r, g, b, _]: [f32; 4]) -> [f32; 3] {
    [r, g, b]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn builds_layers_with_static_detail_transforms() {
        let props: MaterialProperties = serde_json::from_value(json!({
            "detail_diffuse_transform": [0.0, 0.0, 0.0, 0.0],
            "detail_normal_transform": [2.0, 2.0, 0.0, 0.0],
            "primary_albedo_tint": [0.1, 0.2, 0.3, 1.0],
            "secondary_albedo_tint": [0.4, 0.5, 0.6, 1.0],
        }))
        .expect("properties");
        let primary = props.layer(Layer::Primary);
        assert_eq!(primary.detail_diffuse_transform, ANIMATED_DETAIL_TRANSFORM);
        assert_eq!(primary.detail_normal_transform, [2.0, 2.0, 0.0, 0.0]);
        assert_eq!(primary.color, [0.1, 0.2, 0.3]);
        assert_eq!(props.layer(Layer::Secondary).color, [0.4, 0.5, 0.6]);
    }
}
