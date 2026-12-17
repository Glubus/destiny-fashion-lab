//! `TagChips`: the free-form tags of an outfit, each a link to the gallery
//! searched for it, and a way to take one off when the page says so.

use crate::{Icon, icon};
use leptos::prelude::*;

/// `href` gives the address a tag links to (the gallery with that tag).
/// `on_remove`, when set, draws a button beside each tag: only the creator of
/// the outfit gets one.
#[component]
pub fn TagChips(#[prop(into)] tags: Signal<Vec<String>>, href: Callback<String, String>, #[prop(optional)] on_remove: Option<Callback<String>>) -> impl IntoView {
    view! {
        <nav class="gu-tag-chips" aria-label="Tags">
            {move || {
                tags.get()
                    .into_iter()
                    .map(|tag| {
                        let remove = on_remove.map(|remove| {
                            let tag = tag.clone();
                            let label = format!("Remove tag {tag}");
                            view! {
                                <button
                                    type="button"
                                    class="gu-tag-chip-remove"
                                    aria-label=label.clone()
                                    title=label
                                    on:click=move |_| remove.run(tag.clone())
                                >
                                    {icon(Icon::X, 12)}
                                </button>
                            }
                        });
                        view! {
                            <span class="gu-tag-chip">
                                <a class="gu-tag-chip-link" href=href.run(tag.clone())>
                                    {format!("#{tag}")}
                                </a>
                                {remove}
                            </span>
                        }
                    })
                    .collect_view()
            }}
        </nav>
    }
}

crate::css::sheet!("tag_chips");
