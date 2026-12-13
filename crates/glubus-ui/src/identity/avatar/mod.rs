//! `Avatar`: a picture, else an initial.

use leptos::prelude::*;

/// `Avatar`: the player's picture, else the first letter of the name on the accent (also when the picture cannot load).
#[component]
pub fn Avatar(src: Option<String>, #[prop(into)] name: String, #[prop(default = 28)] size: u32, #[prop(optional)] round: bool) -> impl IntoView {
    let failed = RwSignal::new(false);
    let initial = name.chars().next().map_or_else(|| "?".to_owned(), |first| first.to_uppercase().collect());
    let has_picture = src.is_some();
    view! {
        <span class="avatar" class:cut=!round class:round=round class:small=size <= 28 class:photo=move || has_picture && !failed.get() style=format!("--s:{size}px") aria-hidden="true">
            {move || match (&src, failed.get()) {
                (Some(src), false) => view! { <img src=src.clone() alt="" width=size height=size loading="lazy" decoding="async" on:error=move |_| failed.set(true)/> }.into_any(),
                _ => view! { <span class="initial">{initial.clone()}</span> }.into_any(),
            }}
        </span>
    }
}
