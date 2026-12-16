//! `SidePanel` and `TabPane`: the plate of a side column with its tabs, and the panes the tabs switch between. In a collapsed `CollapsibleColumn` the plate and the tabs
//! go and only a `kept` pane stays; on a phone the plate is dropped too and the tabs are the page's own.

use leptos::prelude::*;

/// `tabs` is the tab row; the children are the `TabPane`s, which all stay mounted so switching keeps their state.
#[component]
pub fn SidePanel(#[prop(into)] tabs: ViewFn, children: Children) -> impl IntoView {
    view! {
        <section class="gu-side-panel">
            <div class="gu-side-tabs">{tabs.run()}</div>
            {children()}
        </section>
    }
}

/// One pane, shown unless `hidden`. `id` and `labelled_by` tie it to its tab. A `kept` pane shows even when `hidden`, while the column is collapsed.
#[component]
pub fn TabPane(#[prop(into)] id: String, #[prop(into)] labelled_by: String, #[prop(into)] hidden: Signal<bool>, #[prop(optional)] kept: bool, children: Children) -> impl IntoView {
    view! {
        <div class="gu-tab-pane" class:kept=kept role="tabpanel" id=id aria-labelledby=labelled_by hidden=move || hidden.get()>
            {children()}
        </div>
    }
}

crate::css::sheet!("side_panel");

#[cfg(feature = "gpui")]
pub(crate) mod gpui;
