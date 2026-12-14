//! `EditorLayout`: the editor's page, three columns under the header: a side column, the stage, a side column. On a phone the stage is on top, a row of tabs under it
//! (`phone_tabs`), and one of the side columns fills the rest: the one `phone_side` names. A button by the tabs folds that column away, the stage taking its room.

use crate::{Icon, icon};
use leptos::prelude::*;

/// Which side column a phone shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PhoneSide {
    #[default]
    Left,
    Right,
}

impl PhoneSide {
    fn key(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

/// The window's width up to which the phone layout holds (`(max-width: 760px)`); the page that has folded columns unfolds them there.
pub const PHONE_QUERY: &str = "(max-width: 760px)";

/// `stage` is the main area, a positioned box that clips what is in it. The two sides are `CollapsibleColumn`s, the first one's content being the list of slots a phone scrolls.
/// `phone_folded` hides the phone's column, the tabs staying under the stage; the button by the tabs flips it.
#[component]
pub fn EditorLayout(
    #[prop(into)] phone_side: Signal<PhoneSide>,
    phone_folded: RwSignal<bool>,
    #[prop(into)] left: ViewFn,
    #[prop(into)] stage: ViewFn,
    #[prop(into)] phone_tabs: ViewFn,
    #[prop(into)] right: ViewFn,
) -> impl IntoView {
    view! {
        <div class="gu-editor" data-side=move || phone_side.get().key() data-folded=move || phone_folded.get().then_some("")>
            <div class="gu-editor-left">{left.run()}</div>
            <main class="gu-editor-stage">{stage.run()}</main>
            <div class="gu-editor-tabs">
                {phone_tabs.run()}
                <button
                    type="button"
                    class="gu-editor-fold"
                    aria-expanded=move || (!phone_folded.get()).to_string()
                    aria-label=move || if phone_folded.get() { "Show the panel" } else { "Hide the panel" }
                    on:click=move |_| phone_folded.update(|folded| *folded = !*folded)
                >
                    {move || if phone_folded.get() { icon(Icon::ChevronUp, 18).into_any() } else { icon(Icon::ChevronDown, 18).into_any() }}
                </button>
            </div>
            <div class="gu-editor-right">{right.run()}</div>
        </div>
    }
}

crate::css::sheet!("editor_layout");
