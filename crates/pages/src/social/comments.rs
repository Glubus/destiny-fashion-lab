//! The comments under an outfit: the list, and the form to write one.

use super::{Problem, feed::SocialFeed};
use crate::account::sign_in::SignInLink;
use dfl_types::social::COMMENT_MAX_CHARS;
#[cfg(feature = "hydrate")]
use dfl_types::social::COMMENTS_SHOWN;
use glubus_ui::{ActionButton, ActionKind, CommentRow, NoteKind, PageNote};
use leptos::prelude::*;
use state::account::when;
#[cfg(feature = "hydrate")]
use state::text::{Action, explain};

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

/// The comments of the outfit, the newest first, under their count; below
/// them the form to write one, or the way to sign in. Its author or the
/// outfit's creator (`can_edit_tags`) can delete a comment.
#[component]
pub(super) fn CommentThread(
    feed: SocialFeed,
    can_edit_tags: Memo<bool>,
    signed_out: Signal<bool>,
) -> impl IntoView {
    let comments = Signal::derive(move || {
        feed.current()
            .map(|social| social.comments)
            .unwrap_or_default()
    });
    let comment_count =
        Signal::derive(move || feed.current().map_or(0, |social| social.comment_count));
    let comment_problem = RwSignal::new(None::<String>);
    let delete_comment = Callback::new(move |id: i64| {
        let previous = feed.current();
        comment_problem.set(None);
        feed.edit(|social| {
            social.comments.retain(|comment| comment.id != id);
            social.comment_count = social.comment_count.saturating_sub(1);
        });
        #[cfg(feature = "hydrate")]
        leptos::task::spawn_local(async move {
            if let Err(error) = server_fns::delete_comment(id).await {
                if let Some(previous) = previous {
                    feed.data.set(Some(Ok(previous)));
                }
                comment_problem.set(Some(explain(&error, Action::DeleteComment)));
            }
        });
        #[cfg(not(feature = "hydrate"))]
        let _ = previous;
    });
    view! {
        <section class="social-thread">
            <div class="social-comments-head">
                <h3>"Comments"</h3>
                <span class="social-count">{move || comment_count_label(comment_count.get())}</span>
            </div>
            <div class="social-comments">
                {move || {
                    let list = comments.get();
                    if list.is_empty() {
                        return view! { <PageNote kind=NoteKind::Small>"No comments yet."</PageNote> }
                            .into_any();
                    }
                    list.into_iter()
                        .map(|comment| {
                            let id = comment.id;
                            let can_delete = comment.mine || can_edit_tags.get_untracked();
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
                            <SignInLink href=feed.sign_in_href()/>
                        </div>
                    }
                        .into_any()
                } else {
                    view! { <CommentForm feed problem=comment_problem/> }.into_any()
                }
            }}
        </section>
    }
}

/// The form of a comment: its text, what is wrong with it, and the post that
/// puts the answer at the top of the list. `problem` shows what failed.
#[component]
fn CommentForm(feed: SocialFeed, problem: RwSignal<Option<String>>) -> impl IntoView {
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
        problem.set(None);
        #[cfg(feature = "hydrate")]
        {
            let Some(code) = feed.code.get_value() else {
                return;
            };
            posting.set(true);
            leptos::task::spawn_local(async move {
                match server_fns::add_comment(code, text).await {
                    Ok(comment) => {
                        body.set(String::new());
                        feed.edit(|social| {
                            social.comment_count = social.comment_count.saturating_add(1);
                            social.comments.insert(0, comment);
                            social.comments.truncate(COMMENTS_SHOWN);
                        });
                    }
                    Err(error) => problem.set(Some(explain(&error, Action::Comment))),
                }
                posting.set(false);
            });
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = (feed, text);
    });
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
                <span class="social-counter" class:social-counter-over=move || left.get() < 0>
                    {move || format!("{} / {COMMENT_MAX_CHARS}", comment_length(&body.get()))}
                </span>
                <ActionButton
                    kind=ActionKind::Primary
                    disabled=Signal::derive(move || posting.get() || issue.get().is_some())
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
            <Problem message=problem/>
        </form>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
