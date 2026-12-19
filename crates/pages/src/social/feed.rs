//! The social side of an outfit as the browser reads it.

use crate::account::sign_in::sign_in_then;
use dfl_types::social::Social;
use leptos::prelude::*;
#[cfg(feature = "hydrate")]
use state::text::{Action, explain};

/// The social side of an outfit with a share code, read once and shared by
/// the tab that shows it and the badge of that tab.
#[derive(Clone, Copy)]
pub struct SocialFeed {
    pub(super) code: StoredValue<Option<String>>,
    /// The last answer of the server, or what an optimistic change made of it.
    pub(super) data: Answer,
}

#[cfg(feature = "hydrate")]
type Answer = LocalResource<Result<Social, String>>;
/// The server reads nothing, and holds no `LocalResource`: one read under a
/// `Suspense` makes the server send the fallback for the whole page.
#[cfg(not(feature = "hydrate"))]
type Answer = RwSignal<Option<Result<Social, String>>>;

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
        let data = RwSignal::new(None);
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
            self.current().map(|social| {
                let likes = u32::try_from(social.likes).unwrap_or(u32::MAX);
                let comments = u32::try_from(social.comment_count).unwrap_or(u32::MAX);
                likes.saturating_add(comments)
            })
        })
    }

    /// What was read, once it was and the read did not fail.
    pub(super) fn current(self) -> Option<Social> {
        self.data.get().and_then(|state| state.ok())
    }

    /// Applies `change` to what was read, if it was.
    pub(super) fn edit(self, change: impl FnOnce(&mut Social)) {
        self.data.update(|state| {
            if let Some(Ok(social)) = state {
                change(social);
            }
        });
    }

    /// The address that signs in and returns to the outfit.
    pub(super) fn sign_in_href(self) -> String {
        let path = self
            .code
            .get_value()
            .map_or_else(String::new, |code| format!("/o/{code}"));
        sign_in_then(&path)
    }
}
