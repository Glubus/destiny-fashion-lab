//! The rules of a draw: which entry of a list a number in `0..1` lands on,
//! and the shaders and ornaments the random look takes from the catalog.

use super::settings::{Chosen, Settings};
use dfl_types::{
    catalog::{CatalogEntry, PoolOrnament, ShaderColor},
    outfit::Slot,
    query::catalog::CatalogQuery,
};
use std::collections::HashSet;

/// How many times a shader is looked for under the color rule, each with a
/// new draw of the families asked, before any shader will do.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
const TRIES: usize = 4;

/// The index `draw` in `0..1` lands on among `len`; `None` when `len` is 0.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
pub(in crate::editor::random) fn pick(len: usize, draw: f64) -> Option<usize> {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "a handful of entries"
    )]
    let at = (draw * len as f64) as usize;
    (len > 0).then(|| at.min(len - 1))
}

/// Which of `shaders` shaders each of `places` places wears: every shader
/// at least once while there are places enough, the others as `draw` falls.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
pub(super) fn assign(places: usize, shaders: usize, mut draw: impl FnMut() -> f64) -> Vec<usize> {
    if shaders == 0 {
        return Vec::new();
    }
    let mut order: Vec<usize> = (0..places).collect();
    for end in (1..places).rev() {
        let other = pick(end + 1, draw()).unwrap_or(end);
        order.swap(end, other);
    }
    let mut worn = vec![0; places];
    for (rank, place) in order.into_iter().enumerate() {
        worn[place] = if rank < shaders {
            rank
        } else {
            pick(shaders, draw()).unwrap_or(0)
        };
    }
    worn
}

/// A chosen shader to draw: one with every `base` family that `fits` and is
/// not `taken`, else one that fits and is not taken, else one not taken,
/// else any; `draw` in `0..1` picks among them.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
pub(super) fn draw_chosen<'a>(
    chosen: &'a [Chosen],
    base: &[ShaderColor],
    taken: &[u32],
    fits: impl Fn(&[ShaderColor]) -> bool,
    draw: f64,
) -> Option<&'a Chosen> {
    let fresh = |shader: &&Chosen| !taken.contains(&shader.hash);
    let tiers: [&dyn Fn(&&Chosen) -> bool; 4] = [
        &|shader| {
            fresh(shader)
                && fits(&shader.colors)
                && base.iter().all(|color| shader.colors.contains(color))
        },
        &|shader| fresh(shader) && fits(&shader.colors),
        &fresh,
        &|_| true,
    ];
    tiers.into_iter().find_map(|tier| {
        let found: Vec<&Chosen> = chosen.iter().filter(|shader| tier(shader)).collect();
        pick(found.len(), draw).map(|at| found[at])
    })
}

/// A shader of `pool` for the look: one the account owns (when `owned` is
/// known), with the effect (when asked), that has the colors asked of every
/// shader and the families of `reference` the rule still needs, and that
/// fits the rule and is not `taken`. A new draw of the families is tried
/// while none fits; past [`TRIES`] any shader found will do.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
pub(super) fn draw_shader<'a>(
    pool: &'a [CatalogEntry],
    settings: &Settings,
    reference: Option<&[ShaderColor]>,
    taken: &[u32],
    owned: Option<&HashSet<u32>>,
    mut draw: impl FnMut() -> f64,
) -> Option<&'a CatalogEntry> {
    let allowed: Vec<&CatalogEntry> = pool
        .iter()
        .filter(|shader| owned.is_none_or(|owned| owned.contains(&shader.hash)))
        .filter(|shader| !settings.effect || shader.animated)
        .collect();
    let base: Vec<ShaderColor> = settings
        .colors
        .iter()
        .copied()
        .take(CatalogQuery::MAX_COLORS)
        .collect();
    let with_all = |colors: &[ShaderColor]| -> Vec<&'a CatalogEntry> {
        allowed
            .iter()
            .copied()
            .filter(|shader| colors.iter().all(|color| shader.colors.contains(color)))
            .collect()
    };
    let mut last = Vec::new();
    for _ in 0..TRIES {
        let narrow = reference.map_or_else(
            || base.clone(),
            |reference| settings.shared.filter(&base, reference, draw()),
        );
        let mut found = with_all(&narrow);
        // Nothing has those colors together: the rule is checked below.
        if found.is_empty() && narrow != base {
            found = with_all(&base);
        }
        if found.is_empty() {
            break;
        }
        let fitting: Vec<&CatalogEntry> = found
            .iter()
            .copied()
            .filter(|shader| {
                !taken.contains(&shader.hash)
                    && reference
                        .is_none_or(|reference| settings.shared.fits(reference, &shader.colors))
            })
            .collect();
        if let Some(at) = pick(fitting.len(), draw()) {
            return Some(fitting[at]);
        }
        last = found;
    }
    pick(last.len(), draw()).map(|at| last[at])
}

/// An ornament of `slot` among `pool`, one the account owns when `owned` is
/// known; `draw` in `0..1` picks. `None` when there is none.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
pub(super) fn draw_ornament<'a>(
    pool: &'a [PoolOrnament],
    slot: Slot,
    owned: Option<&HashSet<u32>>,
    draw: f64,
) -> Option<&'a CatalogEntry> {
    let fitting: Vec<&CatalogEntry> = pool
        .iter()
        .filter(|ornament| ornament.slot == slot)
        .map(|ornament| &ornament.entry)
        .filter(|entry| owned.is_none_or(|owned| owned.contains(&entry.hash)))
        .collect();
    pick(fitting.len(), draw).map(|at| fitting[at])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::random::settings::{Shared, test_shader as shader};
    use ShaderColor::{Black, Blue, Red, White};

    fn entry(hash: u32, colors: &[ShaderColor], animated: bool) -> CatalogEntry {
        CatalogEntry {
            game: dfl_types::game::Game::Destiny2,
            hash,
            name: hash.to_string(),
            icon: None,
            exotic: false,
            source: None,
            animated,
            palette: None,
            colors: colors.to_vec(),
        }
    }

    #[test]
    fn owned_only_never_draws_what_the_account_lacks() {
        let pool = [
            entry(1, &[Red], false),
            entry(2, &[Red], false),
            entry(3, &[Red], false),
        ];
        let owned = HashSet::from([2]);
        let settings = Settings::default();
        for draw in [0.0, 0.4, 0.99] {
            let shader = draw_shader(&pool, &settings, None, &[], Some(&owned), || draw);
            assert_eq!(shader.map(|shader| shader.hash), Some(2), "{draw}");
        }
        assert!(draw_shader(&pool, &settings, None, &[], Some(&HashSet::new()), || 0.5).is_none());
        let ornaments = [
            PoolOrnament {
                slot: Slot::Helmet,
                entry: entry(10, &[], false),
            },
            PoolOrnament {
                slot: Slot::Helmet,
                entry: entry(11, &[], false),
            },
            PoolOrnament {
                slot: Slot::Arms,
                entry: entry(12, &[], false),
            },
        ];
        let owned = HashSet::from([11, 12]);
        for draw in [0.0, 0.99] {
            let found = draw_ornament(&ornaments, Slot::Helmet, Some(&owned), draw);
            assert_eq!(found.map(|ornament| ornament.hash), Some(11));
        }
        assert!(draw_ornament(&ornaments, Slot::Legs, None, 0.5).is_none());
    }

    #[test]
    fn the_effect_and_base_colors_narrow_the_shaders() {
        let pool = [
            entry(1, &[Red, Black], true),
            entry(2, &[Red, Black], false),
            entry(3, &[Blue], true),
        ];
        let effect = Settings {
            effect: true,
            ..Settings::default()
        };
        assert_eq!(
            draw_shader(&pool, &effect, None, &[], None, || 0.99).map(|s| s.hash),
            Some(3)
        );
        let red = Settings {
            colors: vec![Red],
            ..Settings::default()
        };
        for draw in [0.0, 0.99] {
            let found = draw_shader(&pool, &red, None, &[], None, || draw);
            assert!(matches!(found.map(|s| s.hash), Some(1 | 2)), "{draw}");
        }
    }

    #[test]
    fn the_color_rule_picks_a_fitting_shader_and_spares_the_taken() {
        let pool = [
            entry(1, &[Red, Black], false),
            entry(2, &[Blue, White], false),
            entry(3, &[Red], false),
        ];
        let clash = Settings {
            shared: Shared::None,
            ..Settings::default()
        };
        let reference = [Red];
        for draw in [0.0, 0.5, 0.99] {
            let found = draw_shader(&pool, &clash, Some(&reference), &[], None, || draw);
            assert_eq!(found.map(|s| s.hash), Some(2), "{draw}");
        }
        // The only fitting shader is taken: another is better than none.
        let found = draw_shader(&pool, &clash, Some(&reference), &[2], None, || 0.0);
        assert!(found.is_some());
    }

    #[test]
    fn every_shader_dresses_a_place_when_there_are_enough() {
        let mut draws = [0.7, 0.1, 0.9, 0.3, 0.5, 0.2, 0.8, 0.4, 0.6]
            .into_iter()
            .cycle();
        let worn = assign(6, 3, || draws.next().unwrap_or(0.0));
        assert_eq!(worn.len(), 6);
        for shader in 0..3 {
            assert!(worn.contains(&shader), "{worn:?}");
        }
        assert!(worn.iter().all(|shader| *shader < 3));
    }

    #[test]
    fn more_shaders_than_places_dress_every_place_once() {
        let mut worn = assign(2, 5, || 0.5);
        worn.sort_unstable();
        assert_eq!(worn, [0, 1]);
        assert!(assign(4, 0, || 0.5).is_empty());
    }

    #[test]
    fn a_chosen_shader_keeps_the_rule_and_its_colors_when_one_can() {
        let chosen = [
            shader(1, &[Red]),
            shader(2, &[Blue, Black]),
            shader(3, &[Blue]),
        ];
        let clash = |colors: &[ShaderColor]| Shared::None.fits(&[Red], colors);
        let found = draw_chosen(&chosen, &[Black], &[], clash, 0.0);
        assert_eq!(found.map(|shader| shader.hash), Some(2));
        // None has every chosen color: the rule still holds.
        let found = draw_chosen(&chosen, &[White], &[2], clash, 0.0);
        assert_eq!(found.map(|shader| shader.hash), Some(3));
    }

    #[test]
    fn with_nothing_fitting_a_chosen_shader_is_still_drawn() {
        let chosen = [shader(1, &[Red])];
        let never = |_: &[ShaderColor]| false;
        assert_eq!(
            draw_chosen(&chosen, &[], &[], never, 0.3).map(|shader| shader.hash),
            Some(1)
        );
        assert_eq!(
            draw_chosen(&chosen, &[], &[1], never, 0.3).map(|shader| shader.hash),
            Some(1)
        );
        assert!(draw_chosen(&[], &[], &[], never, 0.3).is_none());
    }
}
