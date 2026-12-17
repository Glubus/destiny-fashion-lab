//! The social side of a shared outfit, in the editor's Social tab: the heart
//! and its count, the tags people gave it, and what they said under it. Read
//! in the browser, with the visitor's cookie: what is their own (`liked`,
//! `mine`, `can_edit_tags`) is not the server render's to know.

#[cfg(feature = "hydrate")]
use dfl_types::social::COMMENTS_SHOWN;
use dfl_types::{
    query::gallery::GalleryQuery,
    social::{COMMENT_MAX_CHARS, Social, TAGS_MAX, TagError, normalize_tag},
};
use glubus_ui::{
    ActionButton, ActionKind, ButtonKind, CommentRow, LikeButton, LinkButton, NoteKind, PageNote,
    TagChips,
};
use leptos::prelude::*;
use state::account::{LikelySignedIn, Session, when};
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

/// How many characters of a comment the field holds, once trimmed as the
/// server reads it.
fn comment_length(text: &str) -> usize {
    text.trim().chars().count()
}

/// Why `text` is not a comment yet, if it is not.
fn comment_issue(text: &str) -> Option<String> {
    if text.trim().is_empty() {
        Some("Write something first.".to_owned())
    } else if comment_length(text) > COMMENT_MAX_CHARS {
        Some(format!(
            "A comment has at most {COMMENT_MAX_CHARS} characters."
        ))
    } else {
        None
    }
}

/// "1 comment", "4 comments".
fn comment_count_label(count: u64) -> String {
    format!(
        "{count} {}",
        if count == 1 { "comment" } else { "comments" }
    )
}

/// The social side of an outfit with a share code, read once and shared by
/// the tab that shows it and the badge of that tab.
#[derive(Clone, Copy)]
pub struct SocialFeed {
    code: StoredValue<Option<String>>,
    data: LocalResource<Result<Social, String>>,
}

impl SocialFeed {
    /// A feed of `code`'s outfit. Without a code there is no social side to
    /// read.
    #[must_use]
    pub fn new(code: Option<String>) -> Self {
        let stored = StoredValue::new(code);
        // The browser reads it: the answer holds what the visitor may do,
        // which the server render cannot know.
        #[cfg(feature = "hydrate")]
        let data = LocalResource::new(move || async move {
            match stored.get_value() {
                Some(code) => server_fns::outfit_social(code)
                    .await
                    .map_err(|error| explain(&error, Action::ReadSocial)),
                None => Err(String::new()),
            }
        });
        #[cfg(not(feature = "hydrate"))]
        let data = {
            let _ = stored;
            LocalResource::new(|| async { Err::<Social, String>(String::new()) })
        };
        Self { code: stored, data }
    }

    /// Whether the outfit has a share code, so it has a social side.
    #[must_use]
    pub fn is_some(self) -> bool {
        self.code.get_value().is_some()
    }

    /// Likes and comments together, once the browser has them: the badge of
    /// the Social tab. `None` until they are read.
    #[must_use]
    pub fn badge(self) -> Signal<Option<u32>> {
        Signal::derive(move || {
            self.data.get().and_then(|state| state.ok()).map(|social| {
                let likes = u32::try_from(social.likes).unwrap_or(u32::MAX);
                let comments = u32::try_from(social.comment_count).unwrap_or(u32::MAX);
                likes.saturating_add(comments)
            })
        })
    }
}

/// The social side of the outfit with the share code `code`: a like button,
/// its tags, and its comments with the form to write one.
#[component]
pub fn OutfitSocial(feed: SocialFeed) -> impl IntoView {
    let code = feed.code;
    let social = feed.data;
    let Session(me) = expect_context();
    let LikelySignedIn(likely) = expect_context();
    // The last answer of the server, or what an optimistic change made of it.
    // These three are memos: the panel and the editor stay put when a like,
    // a tag or a comment changes the rest.
    let read = move || social.get().and_then(|state| state.ok());
    let loaded = Memo::new(move |_| social.get().is_some());
    let failure = Memo::new(move |_| match social.get() {
        Some(Err(message)) => Some(message),
        _ => None,
    });
    let likes = Signal::derive(move || read().map_or(0, |social| social.likes));
    let liked = Signal::derive(move || read().is_some_and(|social| social.liked));
    let tags = Signal::derive(move || read().map(|social| social.tags).unwrap_or_default());
    let comments = Signal::derive(move || read().map(|social| social.comments).unwrap_or_default());
    let comment_count = Signal::derive(move || read().map_or(0, |social| social.comment_count));
    let can_edit_tags = Memo::new(move |_| read().is_some_and(|social| social.can_edit_tags));
    // The cookie came with the page: the signed-out layout shows while the
    // session is read, rather than a form that swaps away.
    let signed_out = Signal::derive(move || {
        me.with(|me| match me {
            Some(me) => !me.signed_in,
            None => !likely,
        })
    });
    let sign_in_href = move || {
        let path = code
            .get_value()
            .map_or_else(String::new, |code| format!("/o/{code}"));
        format!("/auth/bungie?next={}", crate::percent_encoded(&path))
    };
    let go_sign_in = Callback::new(move |()| {
        #[cfg(feature = "hydrate")]
        if let Some(window) = web_sys::window() {
            let _ = window.location().set_href(&sign_in_href());
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = sign_in_href;
    });
    // A like, a tag change and a comment that failed, each where it happened.
    let like_problem = RwSignal::new(None::<String>);
    let tag_problem = RwSignal::new(None::<String>);
    let comment_problem = RwSignal::new(None::<String>);

    // The heart flips at once and the server says as it stands; a refusal
    // puts it back.
    let toggle_like = Callback::new(move |()| {
        if signed_out.get_untracked() {
            go_sign_in.run(());
            return;
        }
        let Some(current) = read() else { return };
        let liked = !current.liked;
        like_problem.set(None);
        social.update(|state| {
            if let Some(Ok(social)) = state {
                social.liked = liked;
                social.likes = if liked {
                    social.likes.saturating_add(1)
                } else {
                    social.likes.saturating_sub(1)
                };
            }
        });
        #[cfg(feature = "hydrate")]
        {
            let Some(code) = code.get_value() else { return };
            leptos::task::spawn_local(async move {
                match server_fns::set_liked(code, liked).await {
                    Ok(updated) => social.set(Some(Ok(updated))),
                    Err(error) => {
                        social.set(Some(Ok(current)));
                        like_problem.set(Some(explain(&error, Action::Like)));
                    }
                }
            });
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = current;
    });

    // The tags as the creator typed them: the input, what adding it would
    // store, and the save that replaces the whole list.
    let tags_open = RwSignal::new(false);
    let tag_busy = RwSignal::new(false);
    let draft = RwSignal::new(String::new());
    let preview = Signal::derive(move || tag_draft(&draft.get(), &tags.get()));
    let save_tags = Callback::new(move |next: Vec<String>| {
        let previous = tags.get_untracked();
        tag_problem.set(None);
        social.update(|state| {
            if let Some(Ok(social)) = state {
                social.tags = next.clone();
            }
        });
        #[cfg(feature = "hydrate")]
        {
            let Some(code) = code.get_value() else { return };
            tag_busy.set(true);
            leptos::task::spawn_local(async move {
                match server_fns::set_tags(code, next).await {
                    Ok(stored) => social.update(|state| {
                        if let Some(Ok(social)) = state {
                            social.tags = stored;
                        }
                    }),
                    Err(error) => {
                        social.update(|state| {
                            if let Some(Ok(social)) = state {
                                social.tags = previous;
                            }
                        });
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
        match tag_draft(&draft.get_untracked(), &current) {
            TagDraft::Ready(tag) => {
                draft.set(String::new());
                let mut next = current;
                next.push(tag);
                save_tags.run(next);
            }
            TagDraft::Refused(error) => tag_problem.set(Some(error.explanation().to_owned())),
            TagDraft::Taken => tag_problem.set(Some("That tag is already there.".to_owned())),
            TagDraft::Full => {
                tag_problem.set(Some(format!("An outfit has at most {TAGS_MAX} tags.")));
            }
            TagDraft::Empty => {}
        }
    });
    let remove_tag = Callback::new(move |tag: String| {
        let mut next = tags.get_untracked();
        next.retain(|known| *known != tag);
        save_tags.run(next);
    });
    // A tag is a gallery search: its own page lists the outfits that carry it.
    let tag_href = Callback::new(|tag: String| GalleryQuery::default().with_tag(Some(tag)).href());

    // Comments: the form's text, what is wrong with it, and the post that
    // puts the answer at the top of the list.
    let body = RwSignal::new(String::new());
    let posting = RwSignal::new(false);
    let issue = Signal::derive(move || comment_issue(&body.get()));
    let left = Signal::derive(move || {
        i64::try_from(COMMENT_MAX_CHARS)
            .unwrap_or(i64::MAX)
            .saturating_sub(i64::try_from(comment_length(&body.get())).unwrap_or(i64::MAX))
    });
    let post = Callback::new(move |()| {
        if posting.get_untracked() || comment_issue(&body.get_untracked()).is_some() {
            return;
        }
        let text = body.get_untracked();
        comment_problem.set(None);
        #[cfg(feature = "hydrate")]
        {
            let Some(code) = code.get_value() else { return };
            posting.set(true);
            leptos::task::spawn_local(async move {
                match server_fns::add_comment(code, text).await {
                    Ok(comment) => {
                        body.set(String::new());
                        social.update(|state| {
                            if let Some(Ok(social)) = state {
                                social.comment_count = social.comment_count.saturating_add(1);
                                social.comments.insert(0, comment);
                                social.comments.truncate(COMMENTS_SHOWN);
                            }
                        });
                    }
                    Err(error) => comment_problem.set(Some(explain(&error, Action::Comment))),
                }
                posting.set(false);
            });
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = text;
    });
    let delete_comment = Callback::new(move |id: i64| {
        let previous = read();
        comment_problem.set(None);
        social.update(|state| {
            if let Some(Ok(social)) = state {
                social.comments.retain(|comment| comment.id != id);
                social.comment_count = social.comment_count.saturating_sub(1);
            }
        });
        #[cfg(feature = "hydrate")]
        leptos::task::spawn_local(async move {
            if let Err(error) = server_fns::delete_comment(id).await {
                if let Some(previous) = previous {
                    social.set(Some(Ok(previous)));
                }
                comment_problem.set(Some(explain(&error, Action::DeleteComment)));
            }
        });
        #[cfg(not(feature = "hydrate"))]
        let _ = previous;
    });

    view! {
        <div class="social">
            {move || {
                failure
                    .get()
                    .map(|problem| {
                        view! { <PageNote kind=NoteKind::Alert>{problem}</PageNote> }
                    })
            }}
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
                        <TagChips tags href=tag_href/>
                    </Show>
                    <Show when=move || !tags_open.get() && tags.get().is_empty()>
                        <PageNote kind=NoteKind::Small>"No tags yet."</PageNote>
                    </Show>
                    {move || {
                        like_problem
                            .get()
                            .map(|problem| view! { <PageNote kind=NoteKind::Alert>{problem}</PageNote> })
                    }}
                    <Show when=move || tags_open.get() && can_edit_tags.get()>
                        <div class="social-tag-editor">
                            <TagChips tags href=tag_href on_remove=remove_tag/>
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
                            {move || {
                                match preview.get() {
                                    TagDraft::Ready(tag) => {
                                        view! {
                                            <span class="social-tag-preview">{format!("#{tag}")}</span>
                                        }
                                            .into_any()
                                    }
                                    TagDraft::Refused(error) => {
                                        view! {
                                            <PageNote kind=NoteKind::Small>{error.explanation()}</PageNote>
                                        }
                                            .into_any()
                                    }
                                    TagDraft::Taken => {
                                        view! {
                                            <PageNote kind=NoteKind::Small>"That tag is already there."</PageNote>
                                        }
                                            .into_any()
                                    }
                                    TagDraft::Full => {
                                        view! {
                                            <PageNote kind=NoteKind::Small>
                                                {format!("An outfit has at most {TAGS_MAX} tags.")}
                                            </PageNote>
                                        }
                                            .into_any()
                                    }
                                    TagDraft::Empty => ().into_any(),
                                }
                            }}
                            {move || {
                                tag_problem
                                    .get()
                                    .map(|problem| view! { <PageNote kind=NoteKind::Alert>{problem}</PageNote> })
                            }}
                        </div>
                    </Show>
                </div>
                <section class="social-thread">
                    <div class="social-comments-head">
                        <h3>"Comments"</h3>
                        <span class="social-count">
                            {move || comment_count_label(comment_count.get())}
                        </span>
                    </div>
                    <div class="social-comments">
                        {move || {
                            let list = comments.get();
                            if list.is_empty() {
                                return view! {
                                    <PageNote kind=NoteKind::Small>"No comments yet."</PageNote>
                                }
                                    .into_any();
                            }
                            list.into_iter()
                                .map(|comment| {
                                    let id = comment.id;
                                    let can_delete = comment.mine
                                        || can_edit_tags.get_untracked();
                                    let on_delete = can_delete
                                        .then(|| Callback::new(move |()| delete_comment.run(id)));
                                    view! {
                                        <CommentRow
                                            author=comment.author
                                            author_href=format!("/creator/{}", comment.author_id)
                                            body=comment.body
                                            when=when(&comment.created_at)
                                            on_delete=on_delete
                                        />
                                    }
                                })
                                .collect_view()
                                .into_any()
                        }}
                    </div>
                    {move || {
                        let count = comment_count.get();
                        let shown = comments.get().len();
                        (count > u64::try_from(shown).unwrap_or(u64::MAX))
                            .then(|| {
                                view! {
                                    <PageNote kind=NoteKind::Small>
                                        {format!("Showing the {shown} newest of {count} comments.")}
                                    </PageNote>
                                }
                            })
                    }}
                    {move || {
                        if signed_out.get() {
                            view! {
                                <div class="social-sign-in">
                                    <PageNote kind=NoteKind::Hint>
                                        "Sign in with Bungie to comment and like this outfit."
                                    </PageNote>
                                    <LinkButton href=sign_in_href() kind=ButtonKind::Pill external=true>
                                        "Sign in with Bungie"
                                    </LinkButton>
                                </div>
                            }
                                .into_any()
                        } else {
                            view! {
                                <form
                                    class="social-comment-form"
                                    on:submit=move |event| {
                                        event.prevent_default();
                                        post.run(());
                                    }
                                >
                                    <textarea
                                        class="social-comment-input"
                                        rows="3"
                                        placeholder="Say something about this outfit"
                                        aria-label="Comment"
                                        prop:value=move || body.get()
                                        on:input=move |event| body.set(event_target_value(&event))
                                    ></textarea>
                                    <div class="social-comment-foot">
                                        <span
                                            class="social-counter"
                                            class:social-counter-over=move || left.get() < 0
                                        >
                                            {move || {
                                                format!("{} / {COMMENT_MAX_CHARS}", comment_length(&body.get()))
                                            }}
                                        </span>
                                        <ActionButton
                                            kind=ActionKind::Primary
                                            disabled=Signal::derive(move || {
                                                posting.get() || issue.get().is_some()
                                            })
                                            on_press=post
                                        >
                                            {move || if posting.get() { "Posting…" } else { "Post comment" }}
                                        </ActionButton>
                                    </div>
                                    {move || {
                                        (comment_length(&body.get()) > COMMENT_MAX_CHARS)
                                            .then(|| {
                                                view! {
                                                    <PageNote kind=NoteKind::Alert>
                                                        {format!("A comment has at most {COMMENT_MAX_CHARS} characters.")}
                                                    </PageNote>
                                                }
                                            })
                                    }}
                                    {move || {
                                        comment_problem
                                            .get()
                                            .map(|problem| view! { <PageNote kind=NoteKind::Alert>{problem}</PageNote> })
                                    }}
                                </form>
                            }
                                .into_any()
                        }
                    }}
                </section>
            </Show>
        </div>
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

    #[test]
    fn a_comment_is_trimmed_and_bounded() {
        assert_eq!(
            comment_issue("   "),
            Some("Write something first.".to_owned())
        );
        assert_eq!(comment_length("  hi  "), 2);
        assert_eq!(comment_issue(&"x".repeat(COMMENT_MAX_CHARS)), None);
        assert_eq!(
            comment_issue(&"x".repeat(COMMENT_MAX_CHARS + 1)),
            Some(format!(
                "A comment has at most {COMMENT_MAX_CHARS} characters."
            ))
        );
        assert_eq!(comment_count_label(0), "0 comments");
        assert_eq!(comment_count_label(1), "1 comment");
        assert_eq!(comment_count_label(3), "3 comments");
    }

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
