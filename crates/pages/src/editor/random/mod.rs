//! Random picks: one item among what a catalog search finds (the picker's
//! dice), and a whole random look (the stage bar's), as its settings say.

mod draw;
pub(in crate::editor) mod history;
mod panel;
mod settings;

pub(super) use panel::RandomSettings;
#[cfg(feature = "hydrate")]
use settings::PLACES;
pub(super) use settings::{Settings, WEAPON, place, remembered};

#[cfg(feature = "hydrate")]
use super::picker::tile::wear;
use state::outfit::Editor;

#[cfg(feature = "hydrate")]
use dfl_types::{
    catalog::{CatalogEntry, RandomPool, ShaderColor},
    game::{Game, ItemId},
    outfit::{Class, Kind, Label, Slot},
    query::catalog::CatalogQuery,
};
use leptos::prelude::*;
#[cfg(feature = "hydrate")]
use state::outfit::PickerTarget;
#[cfg(feature = "hydrate")]
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use std::{collections::HashSet, sync::Arc};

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
/// when nobody is signed in. When Bungie cannot say what the account owns,
/// nothing is read: a draw never puts what the account lacks under "owned
/// only".
#[cfg(feature = "hydrate")]
async fn first_page(
    query: CatalogQuery,
) -> Option<(dfl_types::catalog::CatalogPage, CatalogQuery)> {
    let query = CatalogQuery { page: 1, ..query };
    match server_fns::catalog(query.clone()).await {
        Ok(page) => Some((page, query)),
        Err(error)
            if query.owned && error.code() == Some(dfl_types::error::ErrorCode::Unauthorized) =>
        {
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

thread_local! {
    /// The pool of each class, read once for as long as the page lives.
    #[cfg(feature = "hydrate")]
    static POOLS: RefCell<HashMap<Class, Rc<RandomPool>>> = RefCell::new(HashMap::new());
}

/// What a random look of `class` draws among: the server gives all of it in
/// one answer, and the draws are made here. `None` when it cannot be read.
#[cfg(feature = "hydrate")]
async fn pool_of(class: Class) -> Option<Rc<RandomPool>> {
    if let Some(pool) = POOLS.with(|pools| pools.borrow().get(&class).cloned()) {
        return Some(pool);
    }
    let pool = Rc::new(server_fns::dice_pool(class).await.ok()?);
    POOLS.with(|pools| pools.borrow_mut().insert(class, pool.clone()));
    Some(pool)
}

/// Puts a random entry of what `query` finds on `target`, then tells
/// `drawn` its id. The list stays where it is. Nothing happens when the
/// search finds nothing or the catalog cannot be read.
#[cfg(feature = "hydrate")]
pub(super) fn pick_random(
    editor: Editor,
    target: PickerTarget,
    query: CatalogQuery,
    drawn: impl FnOnce(ItemId) + 'static,
) {
    leptos::task::spawn_local(async move {
        if let Some(entry) = draw(query).await {
            let id = ItemId::new(entry.game, entry.hash);
            wear(editor, target, id, &entry.label());
            drawn(id);
        }
    });
}

/// Whether `slot` wears a Destiny 1 piece: the random look leaves it be, its
/// pool is Destiny 2's.
#[cfg(feature = "hydrate")]
fn wears_destiny1(editor: Editor, slot: Slot) -> bool {
    editor
        .slot(slot)
        .with_untracked(|pick| pick.item.is_some() && pick.game == Game::Destiny1)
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
impl From<&CatalogEntry> for Drawn {
    fn from(entry: &CatalogEntry) -> Self {
        Self {
            hash: entry.hash,
            label: entry.label(),
            colors: entry.colors.clone(),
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
        game: Game::Destiny2,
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
/// `None` when no shader is kept. The chosen shaders and the pool know
/// theirs; another is looked up by name.
#[cfg(feature = "hydrate")]
async fn kept_reference(
    editor: Editor,
    settings: &Settings,
    pool: &RandomPool,
) -> Option<Vec<ShaderColor>> {
    let hash = (0..PLACES)
        .filter(|place| settings.keep_shader[*place])
        .find_map(|place| match Slot::ALL.get(place) {
            Some(slot) if wears_destiny1(editor, *slot) => None,
            Some(slot) => editor.slot(*slot).get_untracked().shader,
            None => editor.weapon.get_untracked().shader,
        })?;
    if let Some(chosen) = settings.chosen.iter().find(|chosen| chosen.hash == hash) {
        return Some(chosen.colors.clone());
    }
    if let Some(shader) = pool.shaders.iter().find(|shader| shader.hash == hash) {
        return Some(shader.colors.clone());
    }
    let query = CatalogQuery {
        text: editor.label(ItemId::destiny2(hash)),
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

/// The shaders of a look with `places` places to dress, as many as the
/// spread asks; the first one drawn sets the colors unless one is kept
/// (`reference`). They come from the chosen shaders, else the pool; both
/// keep to `owned` when it is given.
#[cfg(feature = "hydrate")]
fn draw_shaders(
    settings: &Settings,
    pool: &RandomPool,
    owned: Option<&HashSet<u32>>,
    mut reference: Option<Vec<ShaderColor>>,
    places: usize,
) -> Vec<Drawn> {
    let count = settings.spread.count(places);
    let chosen: Vec<settings::Chosen> = settings
        .chosen
        .iter()
        .filter(|shader| owned.is_none_or(|owned| owned.contains(&shader.hash)))
        .cloned()
        .collect();
    let mut drawn: Vec<Drawn> = Vec::with_capacity(count);
    for _ in 0..count {
        let taken: Vec<u32> = drawn.iter().map(|shader| shader.hash).collect();
        let shader = if settings.chosen.is_empty() {
            draw::draw_shader(
                &pool.shaders,
                settings,
                reference.as_deref(),
                &taken,
                owned,
                random,
            )
            .map(Drawn::from)
        } else {
            let fits = |colors: &[ShaderColor]| {
                reference
                    .as_deref()
                    .is_none_or(|reference| settings.shared.fits(reference, colors))
            };
            draw::draw_chosen(&chosen, &settings.colors, &taken, fits, random()).map(Drawn::from)
        };
        let Some(shader) = shader else { break };
        reference.get_or_insert_with(|| shader.colors.clone());
        drawn.push(shader);
    }
    drawn
}

/// A random look for the guardian shown, as `settings` say: a random
/// ornament (not an exotic's) on each legendary piece whose ornament is not
/// kept, and shaders on each place whose shader is not kept, their colors
/// tied by the settings' rule. The pieces, an exotic piece's ornament and
/// the weapon stay, and so does what a Destiny 1 piece wears. The look drawn
/// goes first in `history`. With "owned only" on, `owned` (the hashes the
/// account owns, when known) limits what is drawn.
pub(super) fn random_look(
    editor: Editor,
    settings: Settings,
    history: RwSignal<Vec<history::Rolled>>,
    owned: Option<Arc<HashSet<u32>>>,
) {
    #[cfg(feature = "hydrate")]
    leptos::task::spawn_local(async move {
        let class = editor.class.get_untracked();
        let owned = owned.filter(|_| settings.owned);
        let Some(pool) = pool_of(class).await else {
            return;
        };
        // A universal ornament does not go on an exotic piece.
        let exotic_piece = |slot: Slot| {
            let pick = editor.slot(slot).get_untracked();
            pick.item.is_some_and(|hash| {
                editor.labels.with_untracked(|labels| {
                    labels.get(&pick.id(hash)).is_some_and(|label| label.exotic)
                })
            })
        };
        let ornament_slots: Vec<Slot> = Slot::ALL
            .into_iter()
            .filter(|slot| {
                settings.ornaments
                    && !settings.keep_ornament[slot.index()]
                    && !exotic_piece(*slot)
                    && !wears_destiny1(editor, *slot)
            })
            .collect();
        let shader_places: Vec<usize> = (0..PLACES)
            .filter(|place| settings.shaders && !settings.keep_shader[*place])
            .filter(|place| {
                Slot::ALL
                    .get(*place)
                    .is_none_or(|slot| !wears_destiny1(editor, *slot))
            })
            .collect();
        let reference = if shader_places.is_empty() {
            None
        } else {
            kept_reference(editor, &settings, &pool).await
        };
        let shaders = draw_shaders(
            &settings,
            &pool,
            owned.as_deref(),
            reference,
            shader_places.len(),
        );
        for slot in &ornament_slots {
            let target = PickerTarget {
                slot: Some(*slot),
                kind: Kind::Ornament,
            };
            match draw::draw_ornament(&pool.ornaments, *slot, owned.as_deref(), random()) {
                Some(entry) => wear(
                    editor,
                    target,
                    ItemId::new(entry.game, entry.hash),
                    &entry.label(),
                ),
                None => editor.choose(target, None),
            }
        }
        let worn = draw::assign(shader_places.len(), shaders.len(), random);
        for (place, shader) in shader_places.iter().zip(worn) {
            let shader = &shaders[shader];
            let target = PickerTarget {
                slot: Slot::ALL.get(*place).copied(),
                kind: Kind::Shader,
            };
            wear(editor, target, ItemId::destiny2(shader.hash), &shader.label);
        }
        if !ornament_slots.is_empty() || !shaders.is_empty() {
            history::record(history, editor);
        }
    });
    #[cfg(not(feature = "hydrate"))]
    let _ = (editor, settings, history, owned);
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
