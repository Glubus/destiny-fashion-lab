//! `CollapsibleColumn`: a side column of the editor that a button shrinks to its images.

use crate::{Icon, icon};
use leptos::prelude::*;

/// While `collapsed` is set the column carries the `collapsed` class: what is inside hides its text and keeps its tiles. An element with the class `gu-col-hide` is hidden then. `right`
/// is a column at the right edge, whose button points the other way.
#[component]
pub fn CollapsibleColumn(#[prop(into)] label: String, collapsed: RwSignal<bool>, #[prop(optional)] right: bool, children: Children) -> impl IntoView {
    let title = label.clone();
    view! {
        <aside class="gu-col" class:collapsed=move || collapsed.get() class:right=right aria-label=label>
            <div class="gu-col-h">
                <span class="gu-col-title">{title}</span>
                <button
                    type="button"
                    class="gu-col-toggle"
                    aria-expanded=move || (!collapsed.get()).to_string()
                    aria-label=move || if collapsed.get() { "Expand" } else { "Collapse" }
                    on:click=move |_| collapsed.update(|value| *value = !*value)
                >
                    {move || {
                        // The arrow points to the edge the column shrinks towards, or away from it when it opens.
                        if collapsed.get() == right { icon(Icon::ChevronLeft, 16).into_any() } else { icon(Icon::ChevronRight, 16).into_any() }
                    }}
                </button>
            </div>
            {children()}
        </aside>
    }
}

crate::css::sheet!("collapsible_column");
