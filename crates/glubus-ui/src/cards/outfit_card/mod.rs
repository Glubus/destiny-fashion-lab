//! `OutfitCard`: a shared outfit in a grid, its picture, its name, who made it and who it is for.

use super::look_row::{LookIcon, LookRow, LookSize};
use crate::identity::icon::Icon;
use leptos::prelude::*;

/// The title is the link to the outfit and stretches over the whole card; the author is a link of its own (`author_href`), which cannot sit inside the card's link.
/// `image` is the preview; without it the card shows `fallback`. `badge` says what the outfit is for (a class and a body), tinted by `hue`; `author`, when known,
/// shows under the name; `views`, `saves` and `wears` are the small counts at the end of the line (seen, saved to favorites, worn in game), each left out when
/// empty. `children`, if any, sit in the top right corner of the picture (a `SaveToggle`).
/// `status`, when not empty, is a chip at the foot of the picture ("Listed" / "Unlisted" on the author's own page), lit when `status_on`.
/// `look` is the row of pieces under the picture, with a red outline on those the viewer does not own; `missing` says how many that is (`None`: not known, as for a
/// visitor who is not signed in), drawn as a red "Missing N" chip, or a quiet check when it is 0.
#[component]
pub fn OutfitCard(
    #[prop(into)] href: String,
    #[prop(into)] title: String,
    #[prop(optional_no_strip)] image: Option<String>,
    #[prop(optional, into)] fallback: String,
    #[prop(optional, into)] badge: String,
    #[prop(default = 208)] hue: u16,
    #[prop(optional, into)] views: String,
    #[prop(optional, into)] saves: String,
    #[prop(optional, into)] wears: String,
    #[prop(optional, into)] status: String,
    #[prop(optional)] status_on: bool,
    #[prop(optional_no_strip)] author: Option<String>,
    #[prop(optional_no_strip)] author_href: Option<String>,
    #[prop(optional, into)] look: Signal<Vec<LookIcon>>,
    #[prop(optional, into)] missing: Signal<Option<usize>>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    let picture = match image {
        Some(src) => view! { <img src=src alt=title.clone() width="1200" height="630" loading="lazy" decoding="async"/> }.into_any(),
        None => view! { <span class="gu-outfit-none" aria-hidden="true">{fallback}</span> }.into_any(),
    };
    let author = author.map(|author| match author_href {
        Some(href) => view! { <a class="gu-outfit-author gu-outfit-author-link" href=href>{author}</a> }.into_any(),
        None => view! { <span class="gu-outfit-author">{author}</span> }.into_any(),
    });
    view! {
        <article class="gu-outfit" style=format!("--h:{hue}")>
            <span class="gu-outfit-shot">
                {picture}
                {(!badge.is_empty()).then(|| view! { <span class="gu-outfit-badge"><i></i>{badge}</span> })}
                {(!status.is_empty()).then(|| view! { <span class="gu-outfit-status" class:gu-outfit-status-on=status_on>{status}</span> })}
            </span>
            {children.map(|children| view! { <span class="gu-outfit-overlay">{children()}</span> })}
            {move || {
                (!look.with(Vec::is_empty))
                    .then(|| {
                        view! {
                            <span class="gu-outfit-look">
                                <LookRow pieces=look size=LookSize::Large/>
                                {move || match missing.get() {
                                    Some(0) => {
                                        Some(
                                            view! {
                                                <span class="gu-outfit-have" title="You own every piece" role="img" aria-label="You own every piece">
                                                    {crate::icon(Icon::Check, 14)}
                                                </span>
                                            }
                                                .into_any(),
                                        )
                                    }
                                    Some(count) => {
                                        Some(
                                            view! {
                                                <span class="gu-outfit-lack" title="Pieces and shaders you do not own">
                                                    {crate::icon(Icon::Lock, 13)}
                                                    {format!("Missing {count}")}
                                                </span>
                                            }
                                                .into_any(),
                                        )
                                    }
                                    None => None,
                                }}
                            </span>
                        }
                    })
            }}
            <span class="gu-outfit-info">
                <span class="gu-outfit-names">
                    <a class="gu-outfit-title" href=href><b>{title}</b></a>
                    {author}
                </span>
                <span class="gu-outfit-stats">
                    {(!views.is_empty()).then(|| view! {
                        <span class="gu-outfit-stat" title="Views">
                            <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/></svg>
                            {views}
                        </span>
                    })}
                    {(!saves.is_empty()).then(|| view! {
                        <span class="gu-outfit-stat" title="Saved to favorites">
                            {crate::icon(Icon::Bookmark, 14)}
                            {saves}
                        </span>
                    })}
                    {(!wears.is_empty()).then(|| view! {
                        <span class="gu-outfit-stat" title="Worn in game">
                            {crate::icon(Icon::Shirt, 14)}
                            {wears}
                        </span>
                    })}
                </span>
            </span>
        </article>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "outfit_card", css: include_str!("outfit_card.css"), min: include_str!(concat!(env!("OUT_DIR"), "/outfit_card.min.css")) };
