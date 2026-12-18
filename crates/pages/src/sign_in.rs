//! Signing in with Bungie: the link to it, and the gate of the pages that
//! show what the signed-in visitor owns.

use crate::percent_encoded;
use dfl_types::account::Me;
use glubus_ui::{ButtonKind, EmptyState, LinkButton, Loading};
use leptos::prelude::*;
use state::account::Session;

const SIGN_IN_PATH: &str = "/auth/bungie";

/// The address that signs in and then returns to `path`.
pub(crate) fn sign_in_then(path: &str) -> String {
    format!("{SIGN_IN_PATH}?next={}", percent_encoded(path))
}

/// The "Sign in with Bungie" button; `href` is [`sign_in_then`]'s address
/// when the visitor comes back to a page of its own.
#[component]
pub(crate) fn SignInLink(
    #[prop(optional, into)] href: Option<String>,
    #[prop(default = ButtonKind::Pill)] kind: ButtonKind,
) -> impl IntoView {
    let href = href.unwrap_or_else(|| SIGN_IN_PATH.to_owned());
    view! {
        <LinkButton href kind external=true>
            "Sign in with Bungie"
        </LinkButton>
    }
}

/// The empty state that asks a signed-out visitor to sign in.
fn sign_in_prompt(title: &'static str) -> AnyView {
    view! {
        <EmptyState title>
            <SignInLink/>
        </EmptyState>
    }
    .into_any()
}

/// What the read in `found` shows: loading, why it failed, or `body` of what
/// it read.
fn read_state<T: 'static>(found: Option<Result<T, String>>, body: Callback<T, AnyView>) -> AnyView {
    match found {
        None => view! { <Loading/> }.into_any(),
        Some(Err(message)) => view! { <EmptyState title=message/> }.into_any(),
        Some(Ok(read)) => body.run(read),
    }
}

/// A page of what the signed-in visitor owns, read in the browser into
/// `found`. Until the session is known it shows the loading state, or the
/// sign-in prompt (`signed_out` is its title) when the page was not asked
/// for with a session cookie (`likely` is false); then the prompt, or the
/// read's state, with `body` drawing what it read.
#[component]
pub(crate) fn SignedInGate<T>(
    found: RwSignal<Option<Result<T, String>>>,
    signed_out: &'static str,
    body: Callback<T, AnyView>,
    #[prop(default = true)] likely: bool,
) -> impl IntoView
where
    T: Clone + Send + Sync + 'static,
{
    let Session(me) = expect_context();
    move || match me.get() {
        None if !likely => sign_in_prompt(signed_out),
        None => view! { <Loading/> }.into_any(),
        Some(Me {
            available: false, ..
        }) => view! { <EmptyState title="Sign-in with Bungie is not set up on this site"/> }
            .into_any(),
        Some(Me {
            signed_in: false, ..
        }) => sign_in_prompt(signed_out),
        Some(_) => read_state(found.get(), body),
    }
}
