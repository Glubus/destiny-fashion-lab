//! Random picks: one item among what a catalog search finds (the picker's
//! dice), and a whole random look (the stage bar's).

use state::outfit::Editor;

#[cfg(feature = "hydrate")]
use dfl_types::{
    catalog::CatalogEntry,
    outfit::{Kind, Slot},
    query::catalog::CatalogQuery,
};
use leptos::prelude::*;
#[cfg(feature = "hydrate")]
use state::outfit::PickerTarget;

/// Which entry of a search to take: `draw` in `0..1` over `total` entries,
/// as the page (from 1) and the place on that page, `page_size` to a page.
/// `None` when the search finds nothing.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
fn place(total: u64, page_size: u64, draw: f64) -> Option<(u64, usize)> {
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

/// One entry of what `query` finds (its filters held), each as likely as
/// the others, with the page of the search it is on: the first page says
/// how many there are, then the page holding the drawn one is read unless
/// it is the first.
#[cfg(feature = "hydrate")]
async fn draw(query: CatalogQuery) -> Option<(CatalogEntry, u64)> {
    let first = server_fns::catalog(CatalogQuery {
        page: 1,
        ..query.clone()
    })
    .await
    .ok()?;
    let (page, at) = place(
        first.total_items,
        CatalogQuery::PAGE_SIZE,
        js_sys::Math::random(),
    )?;
    let mut items = if page == 1 {
        first.items
    } else {
        server_fns::catalog(CatalogQuery { page, ..query })
            .await
            .ok()?
            .items
    };
    (at < items.len()).then(|| (items.swap_remove(at), page))
}

/// Puts `entry` on `target`, naming it in the editor's labels first.
#[cfg(feature = "hydrate")]
fn wear(editor: Editor, target: PickerTarget, entry: &CatalogEntry) {
    editor.labels.update(|labels| {
        labels.insert(entry.hash, entry.label());
    });
    editor.choose(target, Some(entry.hash));
}

/// Puts a random entry of what `query` finds on `target`, then tells
/// `drawn` its hash and the page of the search it is on. Nothing happens
/// when the search finds nothing or the catalog cannot be read.
#[cfg(feature = "hydrate")]
pub(super) fn pick_random(
    editor: Editor,
    target: PickerTarget,
    query: CatalogQuery,
    drawn: impl FnOnce(u32, u64) + 'static,
) {
    leptos::task::spawn_local(async move {
        if let Some((entry, page)) = draw(query).await {
            wear(editor, target, &entry);
            drawn(entry.hash, page);
        }
    });
}

/// A random look for the guardian shown: a random ornament (not an
/// exotic's) on each legendary piece, and one random shader on every piece
/// and on the weapon, so that the colors go together. The pieces, an exotic
/// piece's ornament and the weapon stay.
pub(super) fn random_look(editor: Editor) {
    #[cfg(feature = "hydrate")]
    leptos::task::spawn_local(async move {
        let class = editor.class.get_untracked();
        let search = |kind, slot| CatalogQuery {
            kind,
            class,
            slot,
            text: String::new(),
            page: 1,
            owned: false,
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
        let slots: Vec<Slot> = Slot::ALL
            .into_iter()
            .filter(|slot| !exotic_piece(*slot))
            .collect();
        let ornaments = futures_util::future::join_all(
            slots
                .into_iter()
                .map(|slot| async move { (slot, draw(search(Kind::Ornament, Some(slot))).await) }),
        );
        let (ornaments, shader) =
            futures_util::future::join(ornaments, draw(search(Kind::Shader, None))).await;
        for (slot, ornament) in ornaments {
            let target = PickerTarget {
                slot: Some(slot),
                kind: Kind::Ornament,
            };
            match ornament {
                Some((entry, _)) => wear(editor, target, &entry),
                None => editor.choose(target, None),
            }
        }
        if let Some((shader, _)) = shader {
            for slot in Slot::ALL.map(Some).into_iter().chain([None]) {
                wear(
                    editor,
                    PickerTarget {
                        slot,
                        kind: Kind::Shader,
                    },
                    &shader,
                );
            }
        }
    });
    #[cfg(not(feature = "hydrate"))]
    let _ = editor;
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn a_draw_lands_on_its_page_and_place() {
        assert_eq!(place(100, 48, 0.0), Some((1, 0)));
        assert_eq!(place(100, 48, 0.5), Some((2, 2)));
        assert_eq!(place(100, 48, 0.999_999), Some((3, 3)));
    }

    #[test]
    fn a_draw_never_passes_the_last_entry() {
        assert_eq!(place(3, 48, 1.0), Some((1, 2)));
    }

    #[test]
    fn nothing_to_draw_from_an_empty_search() {
        assert_eq!(place(0, 48, 0.3), None);
    }
}
