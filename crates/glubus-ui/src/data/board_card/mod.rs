//! `BoardCard`: a card with a title, a link or a note beside it, and a short list under it (the top of a ranking, the maps of a week).

use leptos::prelude::*;

/// `link` is a link at the right of the title (its address and its words), `note` a plain line there instead. `class` is for a list of its own kind
/// (`challenge-card` for `ChallengeRow`s). The children are the rows, `RankRow`s or `ChallengeRow`s.
#[component]
pub fn BoardCard(
    #[prop(into)] title: String,
    #[prop(optional_no_strip)] link: Option<(String, String)>,
    #[prop(optional, into)] note: String,
    #[prop(optional, into)] class: String,
    children: Children,
) -> impl IntoView {
    view! {
        <div class=format!("board-card {class}")>
            <header>
                <h3>{title}</h3>
                {link.map(|(href, label)| view! { <a href=href>{label}</a> })}
                {(!note.is_empty()).then(|| view! { <span>{note}</span> })}
            </header>
            <ol>{children()}</ol>
        </div>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "board_card", css: include_str!("board_card.css"), min: include_str!(concat!(env!("OUT_DIR"), "/board_card.min.css")) };
