//! A shader card's dye colors.

use dfl_types::catalog::DyePalette;
use glubus_ui::PaletteGroup;

/// A shader's dye colors as its card shows them, part by part of the armor.
pub(in crate::editor) fn palette_groups(palette: Option<&DyePalette>) -> Vec<PaletteGroup> {
    palette.map_or_else(Vec::new, |palette| {
        [
            ("Plate", &palette.plate),
            ("Cloth", &palette.cloth),
            ("Suit", &palette.suit),
        ]
        .into_iter()
        .map(|(label, colors)| PaletteGroup {
            label: label.to_owned(),
            colors: colors.clone(),
        })
        .collect()
    })
}
