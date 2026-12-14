//! `Panel`: a bordered surface with a title (`h2`) and its words (`p`).

use leptos::prelude::*;

#[component]
pub fn Panel(children: Children) -> impl IntoView {
    view! { <section class="gu-panel">{children()}</section> }
}

crate::css::sheet!("panel");
