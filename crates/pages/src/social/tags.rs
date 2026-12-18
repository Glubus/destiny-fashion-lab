//! The tags of an outfit and the editor that changes them.

use super::{Problem, feed::SocialFeed};
use dfl_types::{
    query::gallery::GalleryQuery,
    social::{TAGS_MAX, TagError, normalize_tag},
};
use glubus_ui::{ActionButton, ActionKind, NoteKind, PageNote, TagChips};
use leptos::prelude::*;
#[cfg(feature = "hydrate")]
use state::text::{Action, explain};

/// What adding the text of the tag field would do.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TagDraft {
    /// Nothing typed.
    Empty,
    /// The tag it would add, normalized.
    Ready(String),
    /// The outfit already has it.
    Taken,
    /// The outfit has all the tags it may.
    Full,
    /// The text is not a tag: the explanation says why.
    Refused(TagError),
}

impl TagDraft {
    /// Why the text cannot be added, if it cannot and is not empty.
    fn problem(&self) -> Option<String> {
        match self {
            Self::Refused(error) => Some(error.explanation().to_owned()),
            Self::Taken => Some("That tag is already there.".to_owned()),
            Self::Full => Some(format!("An outfit has at most {TAGS_MAX} tags.")),
            Self::Empty | Self::Ready(_) => None,
        }
    }
}

/// `text` added to `tags`, as [`normalize_tag`] reads it.
fn tag_draft(text: &str, tags: &[String]) -> TagDraft {
    if text.trim().is_empty() {
        return TagDraft::Empty;
    }
    match normalize_tag(text) {
        Err(error) => TagDraft::Refused(error),
        Ok(tag) if tags.contains(&tag) => TagDraft::Taken,
        Ok(_) if tags.len() >= TAGS_MAX => TagDraft::Full,
        Ok(tag) => TagDraft::Ready(tag),
    }
}

/// A tag is a gallery search: its own page lists the outfits that carry it.
pub(super) fn tag_href(tag: String) -> String {
    GalleryQuery::default().with_tag(Some(tag)).href()
}

/// What the field shows under it: the tag it would add, or why it cannot.
fn preview_note(draft: TagDraft) -> AnyView {
    if let TagDraft::Ready(tag) = &draft {
        return view! { <span class="social-tag-preview">{format!("#{tag}")}</span> }.into_any();
    }
    draft
        .problem()
        .map(|problem| view! { <PageNote kind=NoteKind::Small>{problem}</PageNote> })
        .into_any()
}

/// The tags as the creator typed them, for as long as `open` and the visitor
/// may change them: the input, what adding it would store, and the save that
/// replaces the whole list.
#[component]
pub(super) fn TagEditor(
    feed: SocialFeed,
    tags: Signal<Vec<String>>,
    open: RwSignal<bool>,
    can_edit_tags: Memo<bool>,
) -> impl IntoView {
    let tag_problem = RwSignal::new(None::<String>);
    let tag_busy = RwSignal::new(false);
    let draft = RwSignal::new(String::new());
    let preview = Signal::derive(move || tag_draft(&draft.get(), &tags.get()));
    let save_tags = Callback::new(move |next: Vec<String>| {
        let previous = tags.get_untracked();
        tag_problem.set(None);
        feed.edit(|social| social.tags = next.clone());
        #[cfg(feature = "hydrate")]
        {
            let Some(code) = feed.code.get_value() else {
                return;
            };
            tag_busy.set(true);
            leptos::task::spawn_local(async move {
                match server_fns::set_tags(code, next).await {
                    Ok(stored) => feed.edit(|social| social.tags = stored),
                    Err(error) => {
                        feed.edit(|social| social.tags = previous);
                        tag_problem.set(Some(explain(&error, Action::SetTags)));
                    }
                }
                tag_busy.set(false);
            });
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = (next, previous);
    });
    let add_tag = Callback::new(move |()| {
        let current = tags.get_untracked();
        let draft_now = tag_draft(&draft.get_untracked(), &current);
        if let TagDraft::Ready(tag) = draft_now {
            draft.set(String::new());
            let mut next = current;
            next.push(tag);
            save_tags.run(next);
        } else if let Some(problem) = draft_now.problem() {
            tag_problem.set(Some(problem));
        }
    });
    let remove_tag = Callback::new(move |tag: String| {
        let mut next = tags.get_untracked();
        next.retain(|known| *known != tag);
        save_tags.run(next);
    });
    let href = Callback::new(tag_href);
    view! {
        <Show when=move || open.get() && can_edit_tags.get()>
            <div class="social-tag-editor">
                <TagChips tags href on_remove=remove_tag/>
                <div class="social-tag-row">
                    <input
                        class="social-tag-input"
                        type="text"
                        spellcheck="false"
                        placeholder="Add a tag"
                        aria-label="New tag"
                        prop:value=move || draft.get()
                        on:input=move |event| draft.set(event_target_value(&event))
                        on:keydown=move |event| {
                            if event.key() == "Enter" || event.key() == "," {
                                event.prevent_default();
                                add_tag.run(());
                            }
                        }
                    />
                    <ActionButton
                        kind=ActionKind::Primary
                        disabled=Signal::derive(move || tag_busy.get())
                        on_press=add_tag
                    >
                        "Add"
                    </ActionButton>
                </div>
                {move || preview_note(preview.get())}
                <Problem message=tag_problem/>
            </div>
        </Show>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the field holds, and what adding it would store.
    #[test]
    fn a_tag_draft_is_read_as_the_server_reads_it() {
        assert_eq!(tag_draft("   ", &[]), TagDraft::Empty);
        assert_eq!(
            tag_draft("  #Iron  Banner_2026 ", &[]),
            TagDraft::Ready("iron-banner-2026".to_owned())
        );
        assert_eq!(
            tag_draft("Iron Banner", &["iron-banner".to_owned()]),
            TagDraft::Taken
        );
        assert_eq!(tag_draft("!", &[]), TagDraft::Refused(TagError::TooShort));
        assert_eq!(
            tag_draft(&"x".repeat(25), &[]),
            TagDraft::Refused(TagError::TooLong)
        );
        let full = (0..TAGS_MAX)
            .map(|index| format!("tag{index}"))
            .collect::<Vec<_>>();
        assert_eq!(tag_draft("new", &full), TagDraft::Full);
    }
}
