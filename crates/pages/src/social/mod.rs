//! The social side of a shared outfit, in the editor's Social tab: the heart
//! and its count, the tags people gave it, and what they said under it. Read
//! in the browser, with the visitor's cookie: what is their own (`liked`,
//! `mine`, `can_edit_tags`) is not the server render's to know.

mod comments;
mod feed;
mod tags;

pub use self::feed::SocialFeed;
use self::{
    comments::CommentThread,
    tags::{TagEditor, tag_href},
};
use glubus_ui::{ActionButton, ActionKind, LikeButton, NoteKind, PageNote, TagChips};
use leptos::prelude::*;
use state::account::{LikelySignedIn, Session};
#[cfg(feature = "hydrate")]
use state::text::{Action, explain};

/// The message of a failure, as an alert where it happened.
#[component]
fn Problem(#[prop(into)] message: Signal<Option<String>>) -> impl IntoView {
    move || {
        message
            .get()
            .map(|problem| view! { <PageNote kind=NoteKind::Alert>{problem}</PageNote> })
    }
}

/// The social side of the outfit with the share code `code`: a like button,
/// its tags, and its comments with the form to write one.
#[component]
pub fn OutfitSocial(feed: SocialFeed) -> impl IntoView {
    let Session(me) = expect_context();
    let LikelySignedIn(likely) = expect_context();
    // These are memos: the panel and the editor stay put when a like, a tag
    // or a comment changes the rest.
    let loaded = Memo::new(move |_| feed.data.get().is_some());
    let failure = Memo::new(move |_| match feed.data.get() {
        Some(Err(message)) => Some(message),
        _ => None,
    });
    let likes = Signal::derive(move || feed.current().map_or(0, |social| social.likes));
    let liked = Signal::derive(move || feed.current().is_some_and(|social| social.liked));
    let tags = Signal::derive(move || feed.current().map(|social| social.tags).unwrap_or_default());
    let can_edit_tags =
        Memo::new(move |_| feed.current().is_some_and(|social| social.can_edit_tags));
    // The cookie came with the page: the signed-out layout shows while the
    // session is read, rather than a form that swaps away.
    let signed_out = Signal::derive(move || {
        me.with(|me| match me {
            Some(me) => !me.signed_in,
            None => !likely,
        })
    });
    let go_sign_in = Callback::new(move |()| {
        #[cfg(feature = "hydrate")]
        if let Some(window) = web_sys::window() {
            let _ = window.location().set_href(&feed.sign_in_href());
        }
    });
    let like_problem = RwSignal::new(None::<String>);
    let tags_open = RwSignal::new(false);

    // The heart flips at once and the server says as it stands; a refusal
    // puts it back.
    let toggle_like = Callback::new(move |()| {
        if signed_out.get_untracked() {
            go_sign_in.run(());
            return;
        }
        let Some(current) = feed.current() else {
            return;
        };
        let liked = !current.liked;
        like_problem.set(None);
        feed.edit(|social| {
            social.liked = liked;
            social.likes = if liked {
                social.likes.saturating_add(1)
            } else {
                social.likes.saturating_sub(1)
            };
        });
        #[cfg(feature = "hydrate")]
        {
            let Some(code) = feed.code.get_value() else {
                return;
            };
            leptos::task::spawn_local(async move {
                match server_fns::set_liked(code, liked).await {
                    Ok(updated) => feed.data.set(Some(Ok(updated))),
                    Err(error) => {
                        feed.data.set(Some(Ok(current)));
                        like_problem.set(Some(explain(&error, Action::Like)));
                    }
                }
            });
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = current;
    });

    view! {
        <div class="social">
            <Problem message=failure/>
            <Show
                when=move || loaded.get() && failure.get().is_none()
                fallback=move || {
                    if failure.get().is_some() {
                        return ().into_any();
                    }
                    view! {
                        <PageNote kind=NoteKind::Small>
                            "Likes, comments and tags load with the outfit."
                        </PageNote>
                    }
                    .into_any()
                }
            >
                <div class="social-top">
                    <div class="social-summary">
                        <LikeButton liked count=likes on_toggle=toggle_like/>
                        <Show when=move || can_edit_tags.get()>
                            <span class="social-edit">
                                <ActionButton
                                    kind=ActionKind::Ghost
                                    on_press=Callback::new(move |()| {
                                        tags_open.update(|open| *open = !*open);
                                    })
                                >
                                    {move || if tags_open.get() { "Done" } else { "Edit tags" }}
                                </ActionButton>
                            </span>
                        </Show>
                    </div>
                    <Show when=move || !tags_open.get()>
                        <TagChips tags href=Callback::new(tag_href)/>
                    </Show>
                    <Show when=move || !tags_open.get() && tags.get().is_empty()>
                        <PageNote kind=NoteKind::Small>"No tags yet."</PageNote>
                    </Show>
                    <Problem message=like_problem/>
                    <TagEditor feed tags open=tags_open can_edit_tags/>
                </div>
                <CommentThread feed can_edit_tags signed_out/>
            </Show>
        </div>
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_comment_s_date_is_worded_from_its_age() {
        assert_eq!(state::account::ago(10.0), "just now");
        assert_eq!(state::account::ago(60.0), "1 minute ago");
        assert_eq!(state::account::ago(7.0 * 3_600.0), "7 hours ago");
        // The server has no clock worth showing: the date itself.
        assert_eq!(
            state::account::when("2026-12-17T10:11:12+00:00"),
            "2026-12-17"
        );
    }
}
