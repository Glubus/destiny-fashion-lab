//! `SearchBox`: a search that works without script.

use crate::{Icon, icon};
use leptos::prelude::*;

/// A form that reloads the page. `hidden` keeps the other choices; `clear_href` shows the "×" when a search is on; `trailing` sits at the right end of the
/// field (a [`crate::FilterMenu`], say).
#[component]
pub fn SearchBox(
    #[prop(into)] action: String,
    #[prop(into)] placeholder: String,
    #[prop(into)] value: String,
    #[prop(optional)] hidden: Vec<(String, String)>,
    #[prop(optional_no_strip)] clear_href: Option<String>,
    /// In a column: as wide as its place, not the filter bar's short field, and it keeps its own height whatever the room.
    #[prop(optional)]
    stacked: bool,
    /// Searches as the text changes, in place: Enter reloads nothing and the callback gets the text.
    #[prop(optional)]
    on_input: Option<Callback<String>>,
    #[prop(optional, into)] trailing: Option<ViewFn>,
) -> impl IntoView {
    view! {
        <form
            class="board-search"
            class:gu-search-stacked=stacked
            method="get"
            action=action
            role="search"
            on:submit=move |event| {
                if on_input.is_some() {
                    event.prevent_default();
                }
            }
        >
            {hidden.into_iter().map(|(name, value)| view! { <input type="hidden" name=name value=value/> }).collect_view()}
            {icon(Icon::Search, 17)}
            <input type="search" name="q" value=value placeholder=placeholder.clone() aria-label=placeholder maxlength="40" autocomplete="off" spellcheck="false" on:input=move |event| {
                if let Some(on_input) = on_input {
                    on_input.run(event_target_value(&event));
                }
            }/>
            {clear_href.map(|href| view! { <a class="search-clear" href=href aria-label="Clear the search">"×"</a> })}
            {trailing.map(|trailing| view! { <div class="search-trailing">{trailing.run()}</div> })}
        </form>
    }
}

crate::css::sheet!("search_box");
