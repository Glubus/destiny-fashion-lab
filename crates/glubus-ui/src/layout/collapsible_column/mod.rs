//! `CollapsibleColumn`: a side column of the editor that a button shrinks to its images.

use crate::{Icon, icon};
use leptos::prelude::*;

/// While `collapsed` is set the column carries the `collapsed` class: what is inside hides its text and keeps its tiles. An element with the class `gu-col-hide` is hidden then. `right`
/// is a column at the right edge, whose button points the other way.
#[component]
pub fn CollapsibleColumn(
    #[prop(into)] label: String,
    collapsed: RwSignal<bool>,
    #[prop(optional)] right: bool,
    /// Its width in pixels, and while collapsed `slim`; without them it is as wide as its content.
    #[prop(optional)]
    width: Option<u16>,
    #[prop(optional)] slim: Option<u16>,
    /// On a phone (`(max-width: 760px)`) the column is a plain block as wide as its place, with no header.
    #[prop(optional)]
    flat_on_phone: bool,
    children: Children,
) -> impl IntoView {
    let title = label.clone();
    let style = [width.map(|px| format!("--gu-col-w:{px}px")), slim.map(|px| format!("--gu-col-slim:{px}px"))].into_iter().flatten().collect::<Vec<_>>().join(";");
    let style = (!style.is_empty()).then_some(style);
    view! {
        <aside
            class="gu-col"
            class:collapsed=move || collapsed.get()
            class:right=right
            class:flat=flat_on_phone
            style=style
            aria-label=label
        >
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

#[cfg(feature = "gpui")]
pub(crate) mod gpui;
