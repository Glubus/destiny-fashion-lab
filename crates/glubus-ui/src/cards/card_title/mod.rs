//! `CardTitle`: the card's title, which is the link to its page, and who made it.

use leptos::prelude::*;

/// `href` is the card's page (none: the title is plain text). `by` is "mapped by" (or "By"), `creator` the name and where its other maps are, when the page has such a place.
#[component]
pub fn CardTitle(
    #[prop(into)] title: String,
    #[prop(optional, into)] href: String,
    #[prop(optional, into)] by: String,
    #[prop(optional_no_strip)] creator: Option<(String, Option<String>)>,
) -> impl IntoView {
    view! {
        <div class="gu-card-title">
            <h3>{if href.is_empty() { view! { <span>{title}</span> }.into_any() } else { view! { <a href=href>{title}</a> }.into_any() }}</h3>
            {creator.map(|(name, href)| view! {
                <p class="gu-card-by">
                    {by}" "
                    {match href {
                        Some(href) => view! { <a href=href>{name}</a> }.into_any(),
                        None => view! { <b>{name}</b> }.into_any(),
                    }}
                </p>
            })}
        </div>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "card_title", css: include_str!("card_title.css"), min: include_str!(concat!(env!("OUT_DIR"), "/card_title.min.css")) };
