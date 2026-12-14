//! `PageNote`: a line that says what is not there (no result, an answer that did not come), or a short word of help.

use leptos::prelude::*;

/// How the note sits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NoteKind {
    /// Centred under a title: the page has nothing to show.
    #[default]
    Page,
    /// At the left, quiet, in the size of the page's text: a word inside a menu or a plate.
    Hint,
    /// As a hint, one step smaller: a note in a side panel.
    Small,
    /// In the danger colour: what was asked for failed.
    Alert,
}

#[component]
pub fn PageNote(#[prop(optional)] kind: NoteKind, children: Children) -> impl IntoView {
    let class = match kind {
        NoteKind::Page => "page-note",
        NoteKind::Hint => "page-note page-note-hint",
        NoteKind::Small => "page-note page-note-small",
        NoteKind::Alert => "page-note page-note-alert",
    };
    view! { <p class=class>{children()}</p> }
}

crate::css::sheet!("page_note");
