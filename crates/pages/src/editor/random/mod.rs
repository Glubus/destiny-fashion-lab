//! Random picks: one item among what a catalog search finds (the picker's
//! dice), and a whole random look (the stage bar's), as its settings say.

mod panel;
mod settings;

pub(super) use panel::RandomSettings;
#[cfg(feature = "hydrate")]
use settings::PLACES;
pub(super) use settings::{Settings, WEAPON, place, remembered};

#[cfg(feature = "hydrate")]
use super::picker::wear;
use state::outfit::Editor;

#[cfg(feature = "hydrate")]
use dfl_types::{
    catalog::{CatalogEntry, ShaderColor},
    outfit::{Kind, Label, Slot},
    query::catalog::CatalogQuery,
};
use leptos::prelude::*;
#[cfg(feature = "hydrate")]
use state::outfit::PickerTarget;

/// Which entry of a search to take: `draw` in `0..1` over `total` entries,
/// as the page (from 1) and the place on that page, `page_size` to a page.
/// `None` when the search finds nothing.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
fn place_in(total: u64, page_size: u64, draw: f64) -> Option<(u64, usize)> {
    if total == 0 || page_size == 0 {
        return None;
    }
    // `draw` is below 1, so the index is below `total`; `min` guards the
    // rounding of a draw a hair under 1.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "a catalog has far fewer entries than f64 counts exactly"
    )]
    let index = ((draw * total as f64) as u64).min(total - 1);
    let at = usize::try_from(index % page_size).ok()?;
    Some((index / page_size + 1, at))
}

/// How long (ms) a random button rests after a draw: the dice turns, then
/// it can be rolled again.
#[cfg(feature = "hydrate")]
pub(super) const REROLL_MS: i32 = 1_000;

/// How many pages of shaders are read for one that keeps the color rule.
#[cfg(feature = "hydrate")]
const TRIES: usize = 4;

/// Sets `rolling` for [`REROLL_MS`]; `false` when it is already set: the
/// press is ignored.
pub(super) fn start_rolling(rolling: RwSignal<bool>) -> bool {
    if rolling.get_untracked() {
        return false;
    }
    rolling.set(true);
    #[cfg(feature = "hydrate")]
    glubus_ui::after(REROLL_MS, move || rolling.set(false));
    true
}

#[cfg(feature = "hydrate")]
fn random() -> f64 {
    js_sys::Math::random()
}

/// The first page of `query`, and the query that read it: "owned only" goes
/// when the account cannot say what it owns.
#[cfg(feature = "hydrate")]
async fn first_page(
    query: CatalogQuery,
) -> Option<(dfl_types::catalog::CatalogPage, CatalogQuery)> {
    let query = CatalogQuery { page: 1, ..query };
    match server_fns::catalog(query.clone()).await {
        Ok(page) => Some((page, query)),
        Err(error) if query.owned && error.refuses_owned_filter() => {
            let query = CatalogQuery {
                owned: false,
                ..query
            };
            let page = server_fns::catalog(query.clone()).await.ok()?;
            Some((page, query))
        }
        Err(_) => None,
    }
}

/// One entry of what `query` finds (its filters held), each as likely as
/// the others: the first page says how many there are, then the page
/// holding the drawn one is read unless it is the first.
#[cfg(feature = "hydrate")]
async fn draw(query: CatalogQuery) -> Option<CatalogEntry> {
    let (first, query) = first_page(query).await?;
    let (page, at) = place_in(first.total_items, CatalogQuery::PAGE_SIZE, random())?;
    let mut items = if page == 1 {
        first.items
    } else {
        server_fns::catalog(CatalogQuery { page, ..query })
            .await
            .ok()?
            .items
    };
    (at < items.len()).then(|| items.swap_remove(at))
}

/// A random page of what `query` finds.
#[cfg(feature = "hydrate")]
async fn draw_page(query: CatalogQuery) -> Option<Vec<CatalogEntry>> {
    let (first, query) = first_page(query).await?;
    let pages = usize::try_from(first.total_pages).ok()?;
    let page = u64::try_from(settings::pick(pages, random())? + 1).ok()?;
    if page == 1 {
        return Some(first.items);
    }
    Some(
        server_fns::catalog(CatalogQuery { page, ..query })
            .await
            .ok()?
            .items,
    )
}

/// Puts a random entry of what `query` finds on `target`, then tells
/// `drawn` its hash. The list stays where it is. Nothing happens when the
/// search finds nothing or the catalog cannot be read.
#[cfg(feature = "hydrate")]
pub(super) fn pick_random(
    editor: Editor,
    target: PickerTarget,
    query: CatalogQuery,
    drawn: impl FnOnce(u32) + 'static,
) {
    leptos::task::spawn_local(async move {
        if let Some(entry) = draw(query).await {
            wear(editor, target, entry.hash, &entry.label());
            drawn(entry.hash);
        }
    });
}

/// A shader drawn for the look.
#[cfg(feature = "hydrate")]
#[derive(Clone)]
struct Drawn {
    hash: u32,
    label: Label,
    colors: Vec<ShaderColor>,
}

#[cfg(feature = "hydrate")]
impl From<CatalogEntry> for Drawn {
    fn from(entry: CatalogEntry) -> Self {
        Self {
            hash: entry.hash,
            label: entry.label(),
            colors: entry.colors,
        }
    }
}

#[cfg(feature = "hydrate")]
impl From<&settings::Chosen> for Drawn {
    fn from(chosen: &settings::Chosen) -> Self {
        Self {
            hash: chosen.hash,
            label: chosen.label.clone(),
            colors: chosen.colors.clone(),
        }
    }
}

/// A shader search under the settings' filters, with `colors`.
#[cfg(feature = "hydrate")]
fn shader_search(editor: Editor, settings: &Settings, colors: Vec<ShaderColor>) -> CatalogQuery {
    CatalogQuery {
        kind: Kind::Shader,
        class: editor.class.get_untracked(),
        slot: None,
        text: String::new(),
        page: 1,
        owned: settings.owned,
        effect: settings.effect,
        colors,
        exotic: None,
    }
}

/// The color families of the first kept shader, which the others follow;
/// `None` when no shader is kept. The chosen shaders know theirs; another
/// is looked up by name.
#[cfg(feature = "hydrate")]
async fn kept_reference(editor: Editor, settings: &Settings) -> Option<Vec<ShaderColor>> {
    let hash = (0..PLACES)
        .filter(|place| settings.keep_shader[*place])
        .find_map(|place| match Slot::ALL.get(place) {
            Some(slot) => editor.slot(*slot).get_untracked().shader,
            None => editor.weapon.get_untracked().shader,
        })?;
    if let Some(chosen) = settings.chosen.iter().find(|chosen| chosen.hash == hash) {
        return Some(chosen.colors.clone());
    }
    let query = CatalogQuery {
        text: editor.label(hash),
        owned: false,
        effect: false,
        ..shader_search(editor, settings, Vec::new())
    };
    let (found, _) = first_page(query).await?;
    found
        .items
        .into_iter()
        .find(|entry| entry.hash == hash)
        .map(|entry| entry.colors)
}

/// One shader that is not `taken` and keeps the color rule with
/// `reference`, among a random page of the search; another page is read
/// while none on it does, and past [`TRIES`] any shader of the last one.
#[cfg(feature = "hydrate")]
async fn draw_shader(
    editor: Editor,
    settings: &Settings,
    reference: Option<&[ShaderColor]>,
    taken: &[u32],
) -> Option<Drawn> {
    let fits = |colors: &[ShaderColor]| {
        reference.is_none_or(|reference| settings.shared.fits(reference, colors))
    };
    if !settings.chosen.is_empty() {
        return settings::draw_chosen(&settings.chosen, &settings.colors, taken, fits, random())
            .map(Drawn::from);
    }
    let mut last = Vec::new();
    for _ in 0..TRIES {
        let narrow = reference.map_or_else(
            || settings.colors.clone(),
            |reference| {
                settings
                    .shared
                    .filter(&settings.colors, reference, random())
            },
        );
        let widened = narrow != settings.colors;
        let mut page = draw_page(shader_search(editor, settings, narrow))
            .await
            .unwrap_or_default();
        // Nothing has those colors together: the rule is checked below.
        if page.is_empty() && widened {
            page = draw_page(shader_search(editor, settings, settings.colors.clone()))
                .await
                .unwrap_or_default();
        }
        if page.is_empty() {
            break;
        }
        let fitting: Vec<usize> = (0..page.len())
            .filter(|at| !taken.contains(&page[*at].hash) && fits(&page[*at].colors))
            .collect();
        if let Some(at) = settings::pick(fitting.len(), random()) {
            return Some(Drawn::from(page.swap_remove(fitting[at])));
        }
        last = page;
    }
    let at = settings::pick(last.len(), random())?;
    Some(Drawn::from(last.swap_remove(at)))
}

/// The shaders of a look with `places` places to dress, as many as the
/// spread asks; the first one drawn sets the colors unless one is kept.
#[cfg(feature = "hydrate")]
async fn draw_shaders(editor: Editor, settings: &Settings, places: usize) -> Vec<Drawn> {
    let count = settings.spread.count(places);
    if count == 0 {
        return Vec::new();
    }
    let mut reference = kept_reference(editor, settings).await;
    let mut drawn: Vec<Drawn> = Vec::with_capacity(count);
    for _ in 0..count {
        let taken: Vec<u32> = drawn.iter().map(|shader| shader.hash).collect();
        let Some(shader) = draw_shader(editor, settings, reference.as_deref(), &taken).await else {
            break;
        };
        reference.get_or_insert_with(|| shader.colors.clone());
        drawn.push(shader);
    }
    drawn
}

/// A random look for the guardian shown, as `settings` say: a random
/// ornament (not an exotic's) on each legendary piece whose ornament is not
/// kept, and shaders on each place whose shader is not kept, their colors
/// tied by the settings' rule. The pieces, an exotic piece's ornament and
/// the weapon stay. The look drawn goes first in `history`.
pub(super) fn random_look(
    editor: Editor,
    settings: Settings,
    history: RwSignal<Vec<super::history::Rolled>>,
) {
    #[cfg(feature = "hydrate")]
    leptos::task::spawn_local(async move {
        let class = editor.class.get_untracked();
        let owned = settings.owned;
        let search = move |slot| CatalogQuery {
            kind: Kind::Ornament,
            class,
            slot: Some(slot),
            text: String::new(),
            page: 1,
            owned,
            effect: false,
            colors: Vec::new(),
            // An exotic ornament fits only an exotic piece.
            exotic: Some(false),
        };
        // A universal ornament does not go on an exotic piece.
        let exotic_piece = |slot: Slot| {
            editor.slot(slot).get_untracked().item.is_some_and(|hash| {
                editor
                    .labels
                    .with_untracked(|labels| labels.get(&hash).is_some_and(|label| label.exotic))
            })
        };
        let ornament_slots: Vec<Slot> = Slot::ALL
            .into_iter()
            .filter(|slot| {
                settings.ornaments && !settings.keep_ornament[slot.index()] && !exotic_piece(*slot)
            })
            .collect();
        let shader_places: Vec<usize> = (0..PLACES)
            .filter(|place| settings.shaders && !settings.keep_shader[*place])
            .collect();
        let ornaments = futures_util::future::join_all(
            ornament_slots
                .iter()
                .map(|slot| async move { (*slot, draw(search(*slot)).await) }),
        );
        let (ornaments, shaders) = futures_util::future::join(
            ornaments,
            draw_shaders(editor, &settings, shader_places.len()),
        )
        .await;
        for (slot, ornament) in ornaments {
            let target = PickerTarget {
                slot: Some(slot),
                kind: Kind::Ornament,
            };
            match ornament {
                Some(entry) => wear(editor, target, entry.hash, &entry.label()),
                None => editor.choose(target, None),
            }
        }
        let worn = settings::assign(shader_places.len(), shaders.len(), random);
        for (place, shader) in shader_places.iter().zip(worn) {
            let shader = &shaders[shader];
            let target = PickerTarget {
                slot: Slot::ALL.get(*place).copied(),
                kind: Kind::Shader,
            };
            wear(editor, target, shader.hash, &shader.label);
        }
        if !ornament_slots.is_empty() || !shaders.is_empty() {
            super::history::record(history, editor);
        }
    });
    #[cfg(not(feature = "hydrate"))]
    let _ = (editor, settings, history);
}

#[cfg(test)]
mod tests {
    use super::place_in;

    #[test]
    fn a_draw_lands_on_its_page_and_place() {
        assert_eq!(place_in(100, 48, 0.0), Some((1, 0)));
        assert_eq!(place_in(100, 48, 0.5), Some((2, 2)));
        assert_eq!(place_in(100, 48, 0.999_999), Some((3, 3)));
    }

    #[test]
    fn a_draw_never_passes_the_last_entry() {
        assert_eq!(place_in(3, 48, 1.0), Some((1, 2)));
    }

    #[test]
    fn nothing_to_draw_from_an_empty_search() {
        assert_eq!(place_in(0, 48, 0.3), None);
    }
}
