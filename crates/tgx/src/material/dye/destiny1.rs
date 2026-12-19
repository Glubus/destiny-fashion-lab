//! Destiny 1 dyes: their own material properties (two colors, a detail
//! tiling, Phong specular), converted to the D2 properties the gear
//! materials read. An approximation: D1 shaded with a Blinn-Phong model,
//! its decals and subsurface scattering are not carried over.

use serde::Deserialize;

use super::{Dye, DyeTextures, MaterialProperties};

/// Remap that leaves its input as it is.
const IDENTITY_REMAP: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
/// Advanced params of a dye without iridescence, fuzz or transmission.
const PLAIN_ADVANCED: [f32; 4] = [-1.0, 0.0, 0.0, 0.0];

/// The `material_properties` of a Destiny 1 dye. Only what the conversion
/// reads is declared.
#[derive(Debug, Clone, Deserialize)]
pub struct Destiny1MaterialProperties {
    /// Tint of the parts drawn with the dye's primary color.
    pub primary_color: [f32; 4],
    /// Tint of the parts drawn with its secondary color.
    pub secondary_color: [f32; 4],
    /// Scale xy, offset zw of both detail textures over the detail UVs.
    pub detail_transform: [f32; 4],
    /// How strongly the detail normal map bends the normals (x).
    #[serde(default)]
    pub detail_normal_contribution_strength: [f32; 4],
}

impl From<&Destiny1MaterialProperties> for MaterialProperties {
    /// Each color tints its layer; the detail diffuse is fully blended, the
    /// detail normal as the dye says (at most fully). Roughness comes from
    /// the gearstack as it is, nothing is metal, worn or emissive.
    fn from(d1: &Destiny1MaterialProperties) -> Self {
        let params = [
            1.0,
            d1.detail_normal_contribution_strength[0].clamp(0.0, 1.0),
            0.0,
            0.0,
        ];
        Self {
            detail_diffuse_transform: d1.detail_transform,
            detail_normal_transform: d1.detail_transform,
            primary_albedo_tint: d1.primary_color,
            primary_material_params: params,
            primary_material_advanced_params: PLAIN_ADVANCED,
            primary_roughness_remap: IDENTITY_REMAP,
            primary_wear_remap: IDENTITY_REMAP,
            primary_worn_albedo_tint: d1.primary_color,
            primary_worn_roughness_remap: IDENTITY_REMAP,
            primary_worn_material_parameters: params,
            secondary_albedo_tint: d1.secondary_color,
            secondary_material_params: params,
            secondary_material_advanced_params: PLAIN_ADVANCED,
            secondary_roughness_remap: IDENTITY_REMAP,
            secondary_wear_remap: IDENTITY_REMAP,
            secondary_worn_albedo_tint: d1.secondary_color,
            secondary_worn_roughness_remap: IDENTITY_REMAP,
            secondary_worn_material_parameters: params,
            ..Self::default()
        }
    }
}

/// A dye of a Destiny 1 gear file.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Destiny1Dye {
    investment_hash: u32,
    slot_type_index: u8,
    material_properties: Destiny1MaterialProperties,
    #[serde(default)]
    textures: DyeTextures,
}

impl From<Destiny1Dye> for Dye {
    fn from(d1: Destiny1Dye) -> Self {
        Self {
            investment_hash: d1.investment_hash,
            slot_type_index: d1.slot_type_index,
            material_properties: (&d1.material_properties).into(),
            textures: d1.textures,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Layer, material::dye::DyeLayer};

    /// The plate dye of Spliced Cosmoclast Helm (3138343136).
    fn plate_dye() -> serde_json::Value {
        json!({
            "hash": 3_622_858_163_u32,
            "investment_hash": 453_715_891,
            "slot_type_index": 0,
            "variant": 0,
            "blend_mode": 0,
            "cloth": false,
            "material_properties": {
                "primary_color": [0.018338, 0.015572, 0.013366, 1.0],
                "secondary_color": [0.811311, 0.0, 0.0, 1.0],
                "detail_transform": [1.7, 1.7, 0.0, 0.0],
                "detail_normal_contribution_strength": [1.5, 1.5, 1.5, 1.5],
                "decal_alpha_map_transform": [1.0, 1.0, 0.0, 0.0],
                "decal_blend_option": 1,
                "specular_properties": [0.436275, 111.0, 0.6, 0.0],
                "subsurface_scattering_strength": [32.3, 1.0, 1.0, 1.0],
            },
            "textures": {
                "diffuse": { "name": "2462278047_gear_detail_speckle_dif", "reference_id": "439b" },
                "normal": { "name": "2462278047_gear_detail_checker_norm", "reference_id": "5487" },
                "decal": { "name": "" },
            },
        })
    }

    #[test]
    fn colors_become_the_tints_of_their_layers() {
        let d1: Destiny1Dye = serde_json::from_value(plate_dye()).expect("D1 dye");
        let dye = Dye::from(d1);
        assert_eq!(dye.investment_hash, 453_715_891);
        assert_eq!(
            dye.textures.diffuse.expect("detail diffuse").name,
            "2462278047_gear_detail_speckle_dif"
        );

        let primary = dye.material_properties.layer(Layer::Primary);
        let secondary = dye.material_properties.layer(Layer::Secondary);
        assert_eq!(primary.color, [0.018338, 0.015572, 0.013366]);
        assert_eq!(secondary.color, [0.811311, 0.0, 0.0]);
        for layer in [primary, secondary] {
            assert_eq!(layer.detail_diffuse_transform, [1.7, 1.7, 0.0, 0.0]);
            assert_eq!(layer.detail_normal_transform, [1.7, 1.7, 0.0, 0.0]);
            // Normal blend clamped to 1; not metal.
            assert_eq!(layer.params, [1.0, 1.0, 0.0, 0.0]);
            assert_eq!(layer.worn_color, layer.color, "wear changes nothing");
            assert_eq!(layer.roughness_remap, DyeLayer::default().roughness_remap);
            assert_eq!(layer.emissive_color, [0.0; 3]);
            assert_eq!(layer.advanced_params[0], -1.0, "no iridescence");
        }
    }

    #[test]
    fn needs_the_colors() {
        let mut dye = plate_dye();
        dye["material_properties"]
            .as_object_mut()
            .expect("properties")
            .remove("primary_color");
        assert!(serde_json::from_value::<Destiny1Dye>(dye).is_err());
    }
}
