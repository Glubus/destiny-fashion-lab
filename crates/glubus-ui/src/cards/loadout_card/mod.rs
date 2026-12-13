//! `LoadoutCard`: an in-game loadout as a card, its name on top and what the guardian wears under it. The card is a link.

use super::look_row::{LookIcon, LookRow};
use crate::identity::icon::Icon;
use leptos::prelude::*;

/// Where a card's share button stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ShareState {
    #[default]
    Idle,
    /// The link is being made.
    Working,
    /// The link went to the clipboard.
    Copied,
    /// It did not work: what to tell, shown on the card.
    Failed(String),
}

impl ShareState {
    fn label(&self) -> &'static str {
        match self {
            Self::Idle | Self::Failed(_) => "Share",
            Self::Working => "Preparing the link…",
            Self::Copied => "Link copied",
        }
    }
}

/// What a card's portrait frame holds: the picture of the guardian once it is made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Portrait {
    /// Not made yet: the frame is an empty plate.
    Pending,
    /// The picture's address.
    Ready(String),
    /// It could not be made: the frame stays, quiet and still.
    Missing,
}

/// `portrait`, when given, adds a 3:4 frame under the name that fills with the picture of the guardian wearing the loadout, as the caller makes it. `look` is the row of pieces under it. `skipped` are the lines of what
/// could not be shown: they are folded under the card, behind their count. With `on_share`, a button at the right of the header (outside the link, so pressing it does not open the card) calls it; `share` says what
/// the button shows.
#[component]
pub fn LoadoutCard(
    #[prop(into)] name: String,
    #[prop(into)] href: String,
    #[prop(optional_no_strip)] portrait: Option<Signal<Portrait>>,
    #[prop(optional, into)] on_share: Option<Callback<()>>,
    #[prop(optional, into)] share: Signal<ShareState>,
    #[prop(optional)] look: Vec<LookIcon>,
    #[prop(optional)] skipped: Vec<String>,
    #[prop(optional, into)] empty: String,
) -> impl IntoView {
    let notes = (!skipped.is_empty()).then(|| {
        let count = skipped.len();
        view! {
            <details class="gu-loadout-notes">
                <summary>{format!("{count} not shown")}</summary>
                <ul>{skipped.into_iter().map(|line| view! { <li>{line}</li> }).collect_view()}</ul>
            </details>
        }
    });
    let portrait = portrait.map(|portrait| {
        view! {
            <span
                class="gu-loadout-portrait"
                data-state=move || match portrait.get() {
                    Portrait::Pending => "pending",
                    Portrait::Ready(_) => "ready",
                    Portrait::Missing => "missing",
                }
            >
                {move || match portrait.get() {
                    Portrait::Ready(src) => Some(view! { <img class="gu-loadout-render" src=src alt="" decoding="async"/> }),
                    Portrait::Pending | Portrait::Missing => None,
                }}
            </span>
        }
    });
    let shareable = on_share.is_some();
    let share_button = on_share.map(|on_share| {
        view! {
            <button
                type="button"
                class="gu-loadout-share"
                class:done=move || share.get() == ShareState::Copied
                class:busy=move || share.get() == ShareState::Working
                title=move || share.with(ShareState::label)
                aria-label=move || share.with(ShareState::label)
                disabled=move || share.get() == ShareState::Working
                on:click=move |_| on_share.run(())
            >
                {move || {
                    let which = if share.get() == ShareState::Copied { Icon::Check } else { Icon::Share };
                    crate::identity::icon::icon(which, 16)
                }}
                {move || (share.get() == ShareState::Copied).then(|| view! { <span class="gu-loadout-share-text" aria-hidden="true">"Link copied"</span> })}
            </button>
            <span class="gu-loadout-status" role="status">
                {move || if share.get() == ShareState::Copied { "Link copied" } else { "" }}
            </span>
        }
    });
    let problem = move || match share.get() {
        ShareState::Failed(message) => Some(view! { <p class="gu-loadout-problem" role="alert">{message}</p> }),
        _ => None,
    };
    view! {
        <article class="gu-loadout-card" class:can-share=shareable>
            <a class="gu-loadout-link" href=href>
                <span class="gu-loadout-head">
                    <span class="gu-loadout-name">{name}</span>
                </span>
                {portrait}
                <span class="gu-loadout-look">
                    <LookRow pieces=look empty/>
                </span>
            </a>
            {share_button}
            {problem}
            {notes}
        </article>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "loadout_card", css: include_str!("loadout_card.css"), min: include_str!(concat!(env!("OUT_DIR"), "/loadout_card.min.css")) };
