//! The keydown listener behind the arrows, for the browser.

use super::{Stepping, step};
use crate::editor::picker::tile::{chosen, wear};
use dfl_types::{catalog::CatalogPage, game::ItemId, outfit::Label, query::catalog::CatalogQuery};
use leptos::{
    ev,
    prelude::*,
    wasm_bindgen::{JsCast, JsValue},
};
use state::outfit::{Editor, PickerTarget};

/// Where an arrow step lands: its place among the entries of the whole find,
/// the page and the place the grid shows it on, and its id and name when
/// that page is already read.
struct Landing {
    at: Option<usize>,
    to: usize,
    page: u64,
    place: usize,
    entry: Option<(ItemId, Label)>,
}

/// The id and name of entry `place` of a page.
fn entry_at(found: &CatalogPage, place: usize) -> Option<(ItemId, Label)> {
    found
        .items
        .get(place)
        .map(|entry| (ItemId::new(entry.game, entry.hash), entry.label()))
}

/// Which way an arrow key steps: `None` for any other key, a held modifier,
/// a press already handled and a visitor typing in a field.
fn arrow(event: &ev::KeyboardEvent) -> Option<bool> {
    let forward = match event.key().as_str() {
        "ArrowRight" | "ArrowDown" => true,
        "ArrowLeft" | "ArrowUp" => false,
        _ => return None,
    };
    let held = event.ctrl_key() || event.alt_key() || event.meta_key() || event.shift_key();
    (!held && !event.default_prevented() && !typing()).then_some(forward)
}

/// Whether focus is in something that keeps the arrows for its caret: an
/// input, a textarea, a select or an editable element.
fn typing() -> bool {
    let Some(element) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.active_element())
    else {
        return false;
    };
    matches!(element.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
        || element
            .closest("[contenteditable]:not([contenteditable=\"false\"])")
            .ok()
            .flatten()
            .is_some()
}

/// Scrolls the grid's chosen tile into view once it is drawn: a step may
/// land past the edge of the list.
fn reveal_chosen() {
    glubus_ui::after(0, || {
        let Some(tile) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| {
                document
                    .query_selector(".gu-item-results .gu-tile.sel")
                    .ok()
                    .flatten()
            })
        else {
            return;
        };
        let options = js_sys::Object::new();
        let _ = js_sys::Reflect::set(
            &options,
            &JsValue::from_str("block"),
            &JsValue::from_str("nearest"),
        );
        let _ = js_sys::Reflect::set(
            &options,
            &JsValue::from_str("behavior"),
            &JsValue::from_str("smooth"),
        );
        if let Ok(scroll) = js_sys::Reflect::get(&tile, &JsValue::from_str("scrollIntoView"))
            && let Some(scroll) = scroll.dyn_ref::<js_sys::Function>()
        {
            let _ = scroll.call1(&tile, &options);
        }
    });
}

/// Where the arrow step `forward` from `chosen` lands, when the grid shows
/// the page `shown` of the find.
fn land(
    results: LocalResource<Result<CatalogPage, String>>,
    chosen: Option<ItemId>,
    shown: u64,
    forward: bool,
) -> Option<Landing> {
    let size = usize::try_from(CatalogQuery::PAGE_SIZE).unwrap_or(1);
    results
        .map(|found| {
            let found = found.as_ref().ok()?;
            // The grid shows the page before while it reads another.
            if found.page != shown {
                return None;
            }
            let total = usize::try_from(found.total_items).ok()?;
            let at = chosen.and_then(|id| {
                let place = found
                    .items
                    .iter()
                    .position(|entry| ItemId::new(entry.game, entry.hash) == id)?;
                usize::try_from(found.page.saturating_sub(1))
                    .ok()?
                    .checked_mul(size)?
                    .checked_add(place)
            });
            let to = step(total, at, forward)?;
            let on = u64::try_from(to / size + 1).unwrap_or(u64::MAX);
            let place = to % size;
            let entry = (on == found.page).then(|| entry_at(found, place)).flatten();
            Some(Landing {
                at,
                to,
                page: on,
                place,
                entry,
            })
        })
        .flatten()
}

/// The entry of the page just read: the last step's. `Some(None)` when the
/// read failed, so the arrows are free again.
fn arrived(
    results: LocalResource<Result<CatalogPage, String>>,
    on: u64,
    place: usize,
) -> Option<Option<(ItemId, Label)>> {
    results
        .map(|found| match found {
            Ok(found) if found.page == on => Some(entry_at(found, place)),
            Ok(_) => None,
            Err(_) => Some(None),
        })
        .flatten()
}

/// The arrow keys step through the list as a press on a tile does. A step
/// onto another page waits for the grid to read that page, then takes the
/// entry there.
pub(in crate::editor::picker) fn listen(
    editor: Editor,
    target: Memo<PickerTarget>,
    page: RwSignal<u64>,
    stepping: Stepping,
    results: LocalResource<Result<CatalogPage, String>>,
) {
    let listener = window_event_listener(ev::keydown, move |event| {
        let Some(forward) = arrow(&event) else {
            return;
        };
        if stepping.get_untracked().is_some() {
            return;
        }
        let target = target.get_untracked();
        let shown = page.get_untracked();
        let Some(Landing {
            at,
            to,
            page: on,
            place,
            entry,
        }) = land(results, chosen(editor, target), shown, forward)
        else {
            return;
        };
        event.prevent_default();
        if at == Some(to) {
            // The end of the list: the choice stays where it is.
            return;
        }
        if let Some((id, label)) = entry {
            wear(editor, target, id, &label);
            reveal_chosen();
            return;
        }
        page.set(on);
        stepping.set(Some((on, place)));
    });
    on_cleanup(move || listener.remove());
    Effect::new(move |_| {
        let Some((on, place)) = stepping.get() else {
            return;
        };
        let Some(entry) = arrived(results, on, place) else {
            return;
        };
        stepping.set(None);
        if let Some((id, label)) = entry {
            wear(editor, target.get_untracked(), id, &label);
            reveal_chosen();
        }
    });
}
