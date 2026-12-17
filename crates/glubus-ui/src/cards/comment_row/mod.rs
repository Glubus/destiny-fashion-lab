//! `CommentRow`: one comment under an outfit: who wrote it, when, what they
//! said, and the button that removes it for its author or the outfit's creator.

use crate::{Icon, IconAction};
use leptos::prelude::*;

/// `author_href` is the page of the commenter's outfits, `when` the date as
/// the page words it ("2 hours ago"). `on_delete` draws a delete button when
/// it is set: the page decides who may remove the comment.
#[component]
pub fn CommentRow(
    #[prop(into)] author: String,
    #[prop(into)] author_href: String,
    #[prop(into)] body: String,
    #[prop(into)] when: String,
    #[prop(optional_no_strip)] on_delete: Option<Callback<()>>,
) -> impl IntoView {
    let delete_label = StoredValue::new(format!("Delete the comment by {author}"));
    view! {
        <article class="gu-comment">
            <header class="gu-comment-head">
                <a class="gu-comment-author" href=author_href>{author}</a>
                <span class="gu-comment-when">{when}</span>
                {on_delete
                    .map(|on_delete| {
                        view! {
                            <span class="gu-comment-tools">
                                <IconAction label=delete_label.get_value() which=Icon::Trash danger=true on_press=on_delete/>
                            </span>
                        }
                    })}
            </header>
            <p class="gu-comment-body">{body}</p>
        </article>
    }
}

crate::css::sheet!("comment_row");
