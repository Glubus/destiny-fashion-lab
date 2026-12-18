//! The catalog's entries, as the panel shows them, and their fetch.

use dfl_types::catalog::{DyePalette, ShaderColor};

/// A catalog entry the panel shows: an item or a shader.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    pub hash: u32,
    pub name: String,
    /// The item's icon path in the catalog (`/common/destiny2_content/icons/…`).
    pub icon: Option<String>,
    /// A shader's color families, as the catalog's `colors` filter names
    /// them; empty for the rest.
    #[serde(default)]
    pub colors: Vec<ShaderColor>,
    /// Whether one of its dyes is animated in game.
    #[serde(default)]
    pub animated: bool,
    /// Exotic armor or ornaments, the rarer sort's key.
    #[serde(default)]
    pub exotic: bool,
    /// Where the item comes from, the source sort's key.
    #[serde(default)]
    pub source: Option<String>,
    /// A shader's dye tints on armor, for the picker's card.
    #[serde(default)]
    pub palette: Option<DyePalette>,
}

/// A page of the catalog, as `/api/catalog` returns it.
#[derive(serde::Deserialize)]
struct Page {
    items: Vec<Row>,
    #[serde(default)]
    total_pages: Option<u64>,
    #[serde(default)]
    total_items: Option<u64>,
}

impl Entry {
    /// The color families a shader's dyes put it in, when the API did not
    /// send them (`colors` is newer than the deployed catalog): the family
    /// of each tint, plate then cloth then suit primary first, each once,
    /// at most three. The thresholds are the catalog import's
    /// (`crates/catalog/src/items/color.rs`).
    pub fn fill_colors(&mut self) {
        if !self.colors.is_empty() {
            return;
        }
        let Some(palette) = &self.palette else {
            return;
        };
        let tints = [
            &palette.plate[0],
            &palette.cloth[0],
            &palette.suit[0],
            &palette.plate[1],
            &palette.cloth[1],
            &palette.suit[1],
        ];
        for tint in tints {
            if let Some(color) = family_of_hex(tint)
                && !self.colors.contains(&color)
            {
                self.colors.push(color);
                if self.colors.len() == 3 {
                    break;
                }
            }
        }
    }
}

/// The family of a `#rrggbb` tint: neutrals by lightness, hues by the
/// catalog import's wheel, browns and pinks by lightness, as
/// `chromatic_family` decides them.
#[must_use]
pub fn family_of_hex(hex: &str) -> Option<ShaderColor> {
    let hex = hex.trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let channel = |at: usize| {
        u8::from_str_radix(&hex[at..at + 2], 16)
            .ok()
            .map(|v| f32::from(v) / 255.0)
    };
    let (r, g, b) = (channel(0)?, channel(2)?, channel(4)?);
    let max = r.max(g).max(b);
    let chroma = max - r.min(g).min(b);
    let light = (max + (max - chroma)) / 2.0;
    if chroma < 0.12 || max < 0.2 {
        return Some(if light < 0.22 {
            ShaderColor::Black
        } else if light > 0.62 {
            ShaderColor::White
        } else {
            ShaderColor::Gray
        });
    }
    let sector = if (max - r).abs() < f32::EPSILON {
        ((g - b) / chroma).rem_euclid(6.0)
    } else if (max - g).abs() < f32::EPSILON {
        (b - r) / chroma + 2.0
    } else {
        (r - g) / chroma + 4.0
    };
    let hue = sector * 60.0;
    let family = match hue {
        h if h < 15.0 => ShaderColor::Red,
        h if h < 40.0 => ShaderColor::Orange,
        h if h < 68.0 => ShaderColor::Yellow,
        h if h < 160.0 => ShaderColor::Green,
        h if h < 200.0 => ShaderColor::Cyan,
        h if h < 255.0 => ShaderColor::Blue,
        h if h < 290.0 => ShaderColor::Purple,
        h if h < 340.0 => ShaderColor::Pink,
        _ => ShaderColor::Red,
    };
    Some(match family {
        ShaderColor::Orange | ShaderColor::Yellow
            if max < 0.55 || (chroma < 0.3 && light < 0.5) =>
        {
            ShaderColor::Brown
        }
        ShaderColor::Red if light > 0.68 => ShaderColor::Pink,
        family => family,
    })
}

#[derive(serde::Deserialize)]
struct Row {
    hash: u32,
    name: String,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    colors: Vec<ShaderColor>,
    #[serde(default)]
    animated: bool,
    #[serde(default)]
    exotic: bool,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    palette: Option<DyePalette>,
}

/// One page of the catalog, fetched through the local store (`--offline`
/// reads the page it already has).
#[must_use]
pub fn fetch(origin: &str, query: &str) -> Vec<Entry> {
    fetch_page(origin, query).0
}

/// One page of the catalog and its totals (`None` when the route did not
/// send them, as an old snapshot's page does not).
#[must_use]
pub fn fetch_page(origin: &str, query: &str) -> (Vec<Entry>, Option<(u64, u64)>) {
    let url = format!("{}/api/catalog?{query}", origin.trim_end_matches('/'));
    let Ok(text) = crate::store::block_on(crate::store::net().text(&url)) else {
        return (Vec::new(), None);
    };
    serde_json::from_str::<Page>(&text).map_or_else(
        |_| (Vec::new(), None),
        |page| {
            let totals = page.total_pages.zip(page.total_items);
            let mut entries: Vec<Entry> = page
                .items
                .into_iter()
                .map(|row| Entry {
                    hash: row.hash,
                    name: row.name,
                    icon: row.icon,
                    colors: row.colors,
                    animated: row.animated,
                    exotic: row.exotic,
                    source: row.source,
                    palette: row.palette,
                })
                .collect();
            for entry in &mut entries {
                entry.fill_colors();
            }
            (entries, totals)
        },
    )
}
