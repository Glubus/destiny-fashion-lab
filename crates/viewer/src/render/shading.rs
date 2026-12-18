//! Gear material kinds, chosen from the stage and flags of a part.

use tgx::Part;

use crate::load::{SHADER_HOLOGRAM, STAGE_TRANSPARENTS};

/// `flags` bit of parts drawn with alpha clipping.
const ALPHA_CLIP_FLAG: u32 = 0x8;
/// Render stage of decals.
const STAGE_DECALS: u8 = 1;

/// Which gear material a part gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shading {
    /// Opaque, alpha-clipped by `gstack.b` when the part's flag says so.
    /// An alpha-clipped part reads `gstack.b` as opacity only: its glow is
    /// off (the white hood of a hologram cloak would turn blue otherwise).
    Main { alpha_clip: bool },
    /// Translucent sheet of a hologram (shader type 2, alpha-clipped):
    /// `gstack.b` is both the opacity and the glow, and the glyph pattern
    /// the shader names is lit by the glow color.
    Hologram,
    /// Decal stage: blended over the parts below by `gstack.b`.
    Decal,
    /// Transparent stage: additive glow, colored by the item's own dyes.
    Emissive { alpha_clip: bool },
    /// Parts of plate-less geometries, textured by name (diffuse, normal,
    /// metalness / roughness / cavity): the gloves and collar every
    /// gauntlet shares. Not in the original, which skips them.
    Static,
}

impl Shading {
    /// The armor branch of `selectMaterial`. Special materials (FOTC
    /// decals, Brave Tiger, textures overriding emissive parts) are not
    /// ported: those parts get these materials.
    pub(super) fn of(part: &Part) -> Self {
        let alpha_clip = part.flags & ALPHA_CLIP_FLAG != 0;
        if part.render_stages.contains(&STAGE_TRANSPARENTS) {
            Self::Emissive { alpha_clip }
        } else if part.render_stages.contains(&STAGE_DECALS) {
            Self::Decal
        } else if alpha_clip && part.shader_type == Some(SHADER_HOLOGRAM) {
            Self::Hologram
        } else {
            Self::Main { alpha_clip }
        }
    }

    /// Whether `gstack.b` of the part glows.
    pub(super) const fn glows(self) -> bool {
        !matches!(self, Self::Main { alpha_clip: true })
    }
}

#[cfg(test)]
mod tests {
    use tgx::DyeTarget;

    use super::*;

    fn part(stages: &[u8], flags: u32, shader_type: i32) -> Part {
        Part {
            index: 0,
            start_index: 0,
            index_count: 3,
            triangles: vec![0, 1, 2],
            dye: DyeTarget {
                slot: 0,
                primary: true,
                investment_decal: false,
            },
            shader_type: Some(shader_type),
            static_textures: Vec::new(),
            variant_shader_index: -1,
            flags,
            render_stages: stages.to_vec(),
            double_sided: false,
        }
    }

    #[test]
    fn alpha_clipped_parts_read_gstack_b_as_opacity_only() {
        // The hood of a hologram cloak: `gstack.b` is 0.5 there, which as a
        // glow would turn the white cloth blue.
        let hood = Shading::of(&part(&[0], 0x4008, 7));
        assert_eq!(hood, Shading::Main { alpha_clip: true });
        assert!(!hood.glows());
        assert!(Shading::of(&part(&[0], 0x4000, 7)).glows());
    }

    #[test]
    fn hologram_sheets_keep_their_glow() {
        let sheet = Shading::of(&part(&[0], 0x4008, SHADER_HOLOGRAM));
        assert_eq!(sheet, Shading::Hologram);
        assert!(sheet.glows());
        // Without the alpha clip flag a type 2 shader is plain armor.
        assert_eq!(
            Shading::of(&part(&[0], 0x4000, SHADER_HOLOGRAM)),
            Shading::Main { alpha_clip: false }
        );
    }

    #[test]
    fn stages_pick_the_emissive_and_decal_materials() {
        assert_eq!(
            Shading::of(&part(&[7], 0x4010, 8)),
            Shading::Emissive { alpha_clip: false }
        );
        assert_eq!(Shading::of(&part(&[1], 0x4000, 7)), Shading::Decal);
    }
}
