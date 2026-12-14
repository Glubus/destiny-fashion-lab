//! `SortControl`: how a list is ordered, a menu of the orders and a button that reverses the one in use.

use crate::{Icon, IconButton, MenuItem, PickMenu};
use leptos::prelude::*;

#[component]
pub fn SortControl(
    #[prop(into)] label: String,
    /// The name of the order in use.
    #[prop(into)]
    current: String,
    items: Vec<MenuItem>,
    #[prop(into)] reverse_href: String,
    #[prop(into)] reverse_label: String,
    reversed: bool,
) -> impl IntoView {
    view! {
        <div class="gu-sort">
            <span class="gu-sort-label">{label}</span>
            <PickMenu label=current icon=None items end=true/>
            <IconButton href=reverse_href label=reverse_label which=Icon::ArrowDownUp on=reversed/>
        </div>
    }
}

crate::css::sheet!("sort_control");
