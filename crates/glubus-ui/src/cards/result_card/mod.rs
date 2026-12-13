//! `ResultCard`, `CardTop` and `CardBottom`: the card of a result list (a map, a marathon, a skin): a cover under a shade, the top, the title, the bottom.

use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// The shell. `hue` (0 to 359) colours the gradient shown when the card has no cover or the cover does not load. Its children are `CardTop`, `CardTitle`,
/// `CardBottom` and `CardActions`.
#[component]
pub fn ResultCard(hue: u16, #[prop(optional_no_strip)] cover: Option<String>, children: Children) -> impl IntoView {
    view! {
        <article class="gu-card" style=format!("--h:{hue}")>
            <div class="gu-card-cover" aria-hidden="true">
                {cover.map(|src| view! {
                    <img src=src alt="" loading="lazy" decoding="async" referrerpolicy="no-referrer"
                        on:error=|event| { if let Some(image) = event.target().and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok()) { image.set_hidden(true) } }/>
                })}
            </div>
            {children()}
        </article>
    }
}

/// The row at the top: chips on the left, what sums the card up on the right.
#[component]
pub fn CardTop(children: Children) -> impl IntoView {
    view! { <div class="gu-card-top">{children()}</div> }
}

/// The row at the bottom: badges on the left, figures on the right.
#[component]
pub fn CardBottom(children: Children) -> impl IntoView {
    view! { <div class="gu-card-bottom">{children()}</div> }
}

/// A column on the right of the top: the rating range over the key counts.
#[component]
pub fn CardSide(children: Children) -> impl IntoView {
    view! { <div class="gu-card-side">{children()}</div> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "result_card", css: include_str!("result_card.css"), min: include_str!(concat!(env!("OUT_DIR"), "/result_card.min.css")) };
