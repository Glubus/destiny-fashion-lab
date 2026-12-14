//! `feature`: a landing page's feature, its words on one side and its picture on the other.

use leptos::prelude::*;

/// `flip` swaps the two sides.
pub fn feature(id: &'static str, kicker: &'static str, title: &'static str, flip: bool, text: impl IntoView, visual: impl IntoView) -> impl IntoView {
    view! {
        <section class="home-feature" class:flip=flip aria-labelledby=id>
            <div class="feature-copy">
                <p class="feature-kicker">{kicker}</p>
                <h2 id=id>{title}</h2>
                {text}
            </div>
            <div class="feature-visual">{visual}</div>
        </section>
    }
}

crate::css::sheet!("feature");
