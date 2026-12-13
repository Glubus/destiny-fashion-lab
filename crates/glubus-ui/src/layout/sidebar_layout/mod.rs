//! `SidebarLayout`: filters on the left of a list, the list on the right. Under 1000 px the filters are behind a button above the list (a checkbox, so no script).

use crate::{Icon, icon};
use leptos::prelude::*;

/// Its children are a `FacetPanel` first, then the list's column (`ResultsColumn`).
#[component]
pub fn SidebarLayout(#[prop(into)] filters: String, #[prop(optional)] active: usize, children: Children) -> impl IntoView {
    view! {
        <div class="gu-browse">
            <input type="checkbox" id="gu-filters-toggle" class="gu-filters-toggle" aria-label=filters.clone()/>
            <label for="gu-filters-toggle" class="gu-filters-open">
                {icon(Icon::SlidersHorizontal, 16)}
                <span>{filters}</span>
                {(active > 0).then(|| view! { <b>{active}</b> })}
            </label>
            {children()}
        </div>
    }
}

/// The list's column: what is above the list and the list.
#[component]
pub fn ResultsColumn(children: Children) -> impl IntoView {
    view! { <div class="gu-results">{children()}</div> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet =
    crate::css::Sheet { name: "sidebar_layout", css: include_str!("sidebar_layout.css"), min: include_str!(concat!(env!("OUT_DIR"), "/sidebar_layout.min.css")) };
