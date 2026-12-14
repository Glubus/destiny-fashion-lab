//! `EditorLayout`: the editor's page, three columns under the header: a side column, the stage, a side column. On a phone the stage is on top, a row of tabs under it
//! (`phone_tabs`), and one of the side columns fills the rest: the one `phone_side` names.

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
#[component]
pub fn EditorLayout(
    #[prop(into)] phone_side: Signal<PhoneSide>,
    #[prop(into)] left: ViewFn,
    #[prop(into)] stage: ViewFn,
    #[prop(into)] phone_tabs: ViewFn,
    #[prop(into)] right: ViewFn,
) -> impl IntoView {
    view! {
        <div class="gu-editor" data-side=move || phone_side.get().key()>
            <div class="gu-editor-left">{left.run()}</div>
            <main class="gu-editor-stage">{stage.run()}</main>
            <div class="gu-editor-tabs">{phone_tabs.run()}</div>
            <div class="gu-editor-right">{right.run()}</div>
        </div>
    }
}

crate::css::sheet!("editor_layout");
