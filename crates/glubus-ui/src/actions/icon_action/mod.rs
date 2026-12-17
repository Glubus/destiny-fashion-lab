//! `IconAction`: a round button that is an icon alone and does something on this page (`IconButton` is a link, `SaveToggle` keeps something).

use crate::{Icon, icon};
use leptos::prelude::*;

/// `label` names it for a screen reader and a tooltip. `danger` is for what destroys something: it turns red when pointed at. Made to sit on a picture, like `SaveToggle`.
#[component]
pub fn IconAction(#[prop(into)] label: String, which: Icon, #[prop(optional)] danger: bool, on_press: Callback<()>) -> impl IntoView {
    view! {
        <button type="button" class="gu-icon-action" class:gu-icon-action-danger=danger aria-label=label.clone() title=label on:click=move |_| on_press.run(())>
            {icon(which, 17)}
        </button>
    }
}

/// Icon buttons (`IconAction`, or a `Dropdown` whose trigger is one) joined into a single pill, a hairline between them.
#[component]
pub fn IconGroup(children: Children) -> impl IntoView {
    view! { <div class="gu-icon-group">{children()}</div> }
}

crate::css::sheet!("icon_action");
