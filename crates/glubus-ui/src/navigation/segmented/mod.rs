//! `Segmented`: a few choices side by side, one chosen; the page keeps the choice in a signal.

use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// The ids that tie a tab list to its panels: tab `i` is `{prefix}-tab-{i}` and controls the element `{prefix}-panel-{i}`. The page gives each panel that id,
/// `role="tabpanel"` and `aria-labelledby` the tab's id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabIds(&'static str);

impl TabIds {
    #[must_use]
    pub const fn new(prefix: &'static str) -> Self {
        Self(prefix)
    }

    /// The id of tab `index`.
    #[must_use]
    pub fn tab(self, index: usize) -> String {
        format!("{}-tab-{index}", self.0)
    }

    /// The id of the panel tab `index` shows.
    #[must_use]
    pub fn panel(self, index: usize) -> String {
        format!("{}-panel-{index}", self.0)
    }
}

/// What a [`Segmented`] is to assistive technology.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SegmentedRole {
    /// A group of buttons, one pressed.
    #[default]
    Toggles,
    /// The tabs of a tab list, with panels the page marks up (see [`TabIds`]): the arrow keys, Home and End move between the tabs.
    Tabs(TabIds),
}

impl SegmentedRole {
    fn tab_ids(self) -> Option<TabIds> {
        match self {
            Self::Toggles => None,
            Self::Tabs(ids) => Some(ids),
        }
    }
}

/// The entry a key moves to from entry `index` of `count` (a tab list, a menu), wrapping at the ends; `None` for a key that moves nowhere.
pub(crate) fn index_after_key(key: &str, index: usize, count: usize) -> Option<usize> {
    match key {
        "ArrowRight" | "ArrowDown" => Some((index + 1) % count),
        "ArrowLeft" | "ArrowUp" => Some((index + count - 1) % count),
        "Home" => Some(0),
        "End" => Some(count - 1),
        _ => None,
    }
}

/// Moves the focus to tab `index`, a sibling of the button the key was pressed on.
fn focus_tab(event: &leptos::ev::KeyboardEvent, index: usize) {
    let tab = event
        .current_target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|button| button.parent_element())
        .and_then(|list| list.child_nodes().item(u32::try_from(index).ok()?))
        .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(tab) = tab {
        let _ = tab.focus();
    }
}

/// The choices as buttons; `selected` is the index of the chosen one. `underline` draws them as tabs with a line under the chosen one, `disabled` says which
/// cannot be chosen now. With [`SegmentedRole::Tabs`] the buttons are a tab list instead of toggles, and choosing follows the focus.
#[component]
pub fn Segmented(
    #[prop(into)] label: String,
    #[prop(into)] options: Vec<String>,
    #[prop(into)] selected: Signal<usize>,
    on_select: Callback<usize>,
    #[prop(optional)] underline: bool,
    /// The tabs share the width, each at least 44 px high: the page's own tab bar on a phone.
    #[prop(optional)]
    bar: bool,
    /// Translucent, for over the stage.
    #[prop(optional)]
    glass: bool,
    #[prop(optional)] disabled: Option<Callback<usize, bool>>,
    #[prop(optional)] role: SegmentedRole,
    /// A small count beside choice `i` (a tab that says how much is inside it), `None` for none; a short list leaves the rest bare.
    #[prop(optional_no_strip)]
    badges: Option<Signal<Vec<Option<u32>>>>,
) -> impl IntoView {
    let ids = role.tab_ids();
    let count = options.len();
    let list_role = if ids.is_some() { "tablist" } else { "group" };
    view! {
        <div class="gu-choice" class:underline=underline class:tabbar=bar class:glass=glass role=list_role aria-label=label>
            {options
                .into_iter()
                .enumerate()
                .map(|(index, text)| {
                    let chosen = move || (selected.get() == index).to_string();
                    view! {
                        <button
                            type="button"
                            role=ids.map(|_| "tab")
                            id=ids.map(|ids| ids.tab(index))
                            aria-controls=ids.map(|ids| ids.panel(index))
                            aria-pressed=move || ids.is_none().then(chosen)
                            aria-selected=move || ids.map(|_| chosen())
                            tabindex=move || ids.map(|_| if selected.get() == index { "0" } else { "-1" })
                            disabled=move || disabled.is_some_and(|off| off.run(index))
                            on:click=move |_| on_select.run(index)
                            on:keydown=move |event| {
                                if ids.is_none() {
                                    return;
                                }
                                if let Some(to) = index_after_key(&event.key(), index, count) {
                                    event.prevent_default();
                                    on_select.run(to);
                                    focus_tab(&event, to);
                                }
                            }
                        >
                            {text}
                            {badges
                                .map(|badges| {
                                    view! {
                                        {move || {
                                            badges
                                                .get()
                                                .get(index)
                                                .copied()
                                                .flatten()
                                                .map(|count| view! { <span class="gu-seg-badge">{count}</span> })
                                        }}
                                    }
                                })}
                        </button>
                    }
                })
                .collect_view()}
        </div>
    }
}

crate::css::sheet!("segmented");

#[cfg(feature = "gpui")]
pub(crate) mod gpui;

#[cfg(test)]
mod tests {
    use super::index_after_key;

    #[test]
    fn arrows_wrap_around_the_ends() {
        assert_eq!(index_after_key("ArrowRight", 2, 3), Some(0));
        assert_eq!(index_after_key("ArrowLeft", 0, 3), Some(2));
        assert_eq!(index_after_key("ArrowDown", 0, 3), Some(1));
    }

    #[test]
    fn home_and_end_go_to_the_ends() {
        assert_eq!(index_after_key("Home", 2, 3), Some(0));
        assert_eq!(index_after_key("End", 0, 3), Some(2));
    }

    #[test]
    fn other_keys_stay_put() {
        assert_eq!(index_after_key("Enter", 1, 3), None);
    }
}
