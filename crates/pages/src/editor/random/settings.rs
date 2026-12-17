//! What the random look draws and what it keeps, remembered by the browser,
//! and the rules that tie its shaders' colors together.

use dfl_types::{
    catalog::ShaderColor,
    outfit::{Label, Slot},
    query::catalog::CatalogQuery,
};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// The places a shader goes: the five armor slots, then the weapon.
pub(in crate::editor) const PLACES: usize = 6;
/// The weapon's place among [`PLACES`].
pub(in crate::editor) const WEAPON: usize = 5;

#[cfg(feature = "hydrate")]
const KEY: &str = "d2fl-random-settings";

/// The place of a slot (`None`: the weapon) among [`PLACES`].
pub(in crate::editor) fn place(slot: Option<Slot>) -> usize {
    slot.map_or(WEAPON, Slot::index)
}

/// How many different shaders a look gets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::editor) enum Spread {
    #[default]
    One,
    Two,
    Three,
    /// One for each place drawn.
    Each,
}

impl Spread {
    pub const ALL: [Self; 4] = [Self::One, Self::Two, Self::Three, Self::Each];

    pub const fn label(self) -> &'static str {
        match self {
            Self::One => "1",
            Self::Two => "2",
            Self::Three => "3",
            Self::Each => "Each piece",
        }
    }

    /// How many shaders dress `places` places.
    #[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
    pub fn count(self, places: usize) -> usize {
        let wanted = match self {
            Self::One => 1,
            Self::Two => 2,
            Self::Three => 3,
            Self::Each => places,
        };
        wanted.min(places)
    }
}

/// How many color families a shader drawn shares with the reference: the
/// first one drawn, or a kept one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::editor) enum Shared {
    /// No rule.
    #[default]
    Any,
    /// None: the colors clash.
    None,
    /// At least one.
    One,
    /// Two, or all of the reference's when it has fewer.
    Two,
}

impl Shared {
    pub const ALL: [Self; 4] = [Self::Any, Self::None, Self::One, Self::Two];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::None => "0",
            Self::One => "1",
            Self::Two => "2",
        }
    }

    /// How many of `reference`'s families a fitting shader has.
    #[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
    fn needed(self, reference: &[ShaderColor]) -> usize {
        match self {
            Self::Any | Self::None => 0,
            Self::One => 1.min(reference.len()),
            Self::Two => 2.min(reference.len()),
        }
    }

    /// Whether `candidate` keeps the rule with `reference`. A shader whose
    /// colors the catalog has not read yet fits any rule.
    #[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
    pub fn fits(self, reference: &[ShaderColor], candidate: &[ShaderColor]) -> bool {
        if reference.is_empty() || candidate.is_empty() {
            return true;
        }
        let common = candidate
            .iter()
            .filter(|color| reference.contains(color))
            .count();
        match self {
            Self::None => common == 0,
            _ => common >= self.needed(reference),
        }
    }

    /// The color filter of a search for a shader that keeps the rule:
    /// `base` (the colors asked of every shader), then the families of
    /// `reference` it still needs, `draw` in `0..1` choosing which. At most
    /// [`CatalogQuery::MAX_COLORS`]; the search's answer is checked with
    /// [`Self::fits`] all the same.
    #[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
    pub fn filter(
        self,
        base: &[ShaderColor],
        reference: &[ShaderColor],
        draw: f64,
    ) -> Vec<ShaderColor> {
        let mut colors: Vec<ShaderColor> = base
            .iter()
            .copied()
            .take(CatalogQuery::MAX_COLORS)
            .collect();
        let shared = colors
            .iter()
            .filter(|color| reference.contains(color))
            .count();
        let mut missing: Vec<ShaderColor> = reference
            .iter()
            .filter(|color| !colors.contains(color))
            .copied()
            .collect();
        if let Some(first) = pick(missing.len(), draw) {
            missing.swap(0, first);
        }
        let room = CatalogQuery::MAX_COLORS - colors.len();
        colors.extend(
            missing
                .into_iter()
                .take(self.needed(reference).saturating_sub(shared).min(room)),
        );
        colors
    }
}

/// A shader the random look may draw, as the catalog showed it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::editor) struct Chosen {
    pub hash: u32,
    pub label: Label,
    #[serde(default)]
    pub colors: Vec<ShaderColor>,
}

/// What the random look draws and what it keeps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::editor) struct Settings {
    /// It draws ornaments.
    pub ornaments: bool,
    /// It draws shaders.
    pub shaders: bool,
    /// The ornament of each armor slot stays.
    pub keep_ornament: [bool; 5],
    /// The shader of each place stays.
    pub keep_shader: [bool; PLACES],
    pub spread: Spread,
    pub shared: Shared,
    /// Families every shader drawn has (at most [`CatalogQuery::MAX_COLORS`]).
    pub colors: Vec<ShaderColor>,
    /// Only shaders with an effect in game.
    pub effect: bool,
    /// Only what the account owns.
    pub owned: bool,
    /// Shaders are drawn among these alone; empty: the whole catalog.
    pub chosen: Vec<Chosen>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ornaments: true,
            shaders: true,
            keep_ornament: [false; 5],
            keep_shader: [false; PLACES],
            spread: Spread::default(),
            shared: Shared::default(),
            colors: Vec::new(),
            effect: false,
            owned: false,
            chosen: Vec::new(),
        }
    }
}

impl Settings {
    /// Whether everything of `place` stays (the weapon has only its shader).
    pub fn slot_kept(&self, place: usize) -> bool {
        self.keep_shader[place] && self.keep_ornament.get(place).is_none_or(|kept| *kept)
    }

    /// Keeps all of `place`, or lets all of it go when it is all kept.
    pub fn toggle_slot(&mut self, place: usize) {
        let keep = !self.slot_kept(place);
        self.keep_shader[place] = keep;
        if let Some(ornament) = self.keep_ornament.get_mut(place) {
            *ornament = keep;
        }
    }

    pub fn any_kept(&self) -> bool {
        self.keep_ornament.contains(&true) || self.keep_shader.contains(&true)
    }

    pub fn keep_nothing(&mut self) {
        self.keep_ornament = [false; 5];
        self.keep_shader = [false; PLACES];
    }

    /// Adds `shader` to the chosen ones, or takes it out.
    pub fn toggle_chosen(&mut self, shader: Chosen) {
        match self
            .chosen
            .iter()
            .position(|known| known.hash == shader.hash)
        {
            Some(at) => {
                self.chosen.remove(at);
            }
            None => self.chosen.push(shader),
        }
    }

    #[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
    fn parse(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }
}

/// The settings, read from the browser once hydrated and written back at
/// each change.
pub(in crate::editor) fn remembered() -> RwSignal<Settings> {
    let settings = RwSignal::new(Settings::default());
    #[cfg(feature = "hydrate")]
    Effect::new(move |read: Option<()>| {
        let storage = window().local_storage().ok().flatten();
        if read.is_none()
            && let Some(text) = storage
                .as_ref()
                .and_then(|storage| storage.get_item(KEY).ok().flatten())
        {
            settings.set(Settings::parse(&text));
        }
        settings.with(|settings| {
            // Storage full or refused: the settings last until the page is left.
            if let (Some(storage), Ok(text)) = (storage, serde_json::to_string(settings)) {
                let _ = storage.set_item(KEY, &text);
            }
        });
    });
    settings
}

/// The index `draw` in `0..1` lands on among `len`; `None` when `len` is 0.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
pub(super) fn pick(len: usize, draw: f64) -> Option<usize> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use ShaderColor::{Black, Blue, Red, White};

    fn shader(hash: u32, colors: &[ShaderColor]) -> Chosen {
        Chosen {
            hash,
            label: Label {
                name: hash.to_string(),
                icon: None,
                exotic: false,
                source: None,
                animated: false,
                palette: None,
            },
            colors: colors.to_vec(),
        }
    }

    #[test]
    fn the_rule_counts_the_families_in_common() {
        let reference = [Red, Black];
        assert!(Shared::None.fits(&reference, &[Blue, White]));
        assert!(!Shared::None.fits(&reference, &[Blue, Black]));
        assert!(Shared::One.fits(&reference, &[Blue, Black]));
        assert!(!Shared::One.fits(&reference, &[Blue, White]));
        assert!(Shared::Two.fits(&reference, &[Black, Red]));
        assert!(!Shared::Two.fits(&reference, &[Black, Blue]));
        assert!(Shared::Any.fits(&reference, &[Blue]));
    }

    #[test]
    fn two_in_common_with_a_one_color_reference_asks_that_one() {
        assert!(Shared::Two.fits(&[Red], &[Red, Blue]));
        assert!(!Shared::Two.fits(&[Red], &[Blue]));
    }

    #[test]
    fn unknown_colors_fit_any_rule() {
        assert!(Shared::None.fits(&[], &[Red]));
        assert!(Shared::Two.fits(&[Red, Black], &[]));
    }

    #[test]
    fn the_filter_adds_what_the_rule_still_needs() {
        assert_eq!(Shared::One.filter(&[], &[Red, Black], 0.9), [Black]);
        assert_eq!(Shared::Two.filter(&[], &[Red, Black], 0.0), [Red, Black]);
        // A chosen color the reference has already counts.
        assert_eq!(Shared::One.filter(&[Red], &[Red, Black], 0.9), [Red]);
        // No more than the catalog combines.
        assert_eq!(
            Shared::Two.filter(&[Blue, White], &[Red, Black], 0.0),
            [Blue, White]
        );
        assert_eq!(Shared::Two.filter(&[Blue], &[Red, Black], 0.0), [Blue, Red]);
        assert_eq!(Shared::None.filter(&[Blue], &[Red], 0.5), [Blue]);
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
    fn the_spread_never_passes_the_places() {
        assert_eq!(Spread::Three.count(2), 2);
        assert_eq!(Spread::Each.count(4), 4);
        assert_eq!(Spread::One.count(0), 0);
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

    #[test]
    fn a_slot_lock_keeps_both_and_lets_both_go() {
        let mut settings = Settings::default();
        settings.keep_shader[0] = true;
        assert!(!settings.slot_kept(0));
        settings.toggle_slot(0);
        assert!(settings.keep_ornament[0] && settings.keep_shader[0]);
        settings.toggle_slot(0);
        assert!(!settings.any_kept());
        settings.toggle_slot(WEAPON);
        assert!(settings.slot_kept(WEAPON) && settings.keep_shader[WEAPON]);
    }

    #[test]
    fn stored_settings_read_back_and_unknown_text_gives_the_defaults() {
        let mut settings = Settings {
            spread: Spread::Each,
            shared: Shared::Two,
            colors: vec![Red],
            ..Settings::default()
        };
        settings.toggle_chosen(shader(4, &[Blue]));
        let text = serde_json::to_string(&settings).expect("serializable");
        assert_eq!(Settings::parse(&text), settings);
        assert_eq!(Settings::parse("not json"), Settings::default());
        // A field added later takes its default.
        assert!(Settings::parse(r#"{"effect":true}"#).ornaments);
    }
}
