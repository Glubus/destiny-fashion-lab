//! The outfits the signed-in visitor saved: which codes they are (to fill the
//! bookmark of a card), the toggle on a card, and `/saved`, the list.
//!
//! The set of codes is asked once, in the browser, when the session is known:
//! the pages (gallery, creator) are the same for everyone when the server
//! renders them, so the toggle appears after hydration and only for a
//! signed-in visitor. One request for all codes replaces a `saved` flag on
//! every card, which would make each gallery page depend on who reads it.

use crate::account::{ImportNotice, Notice, Session};
use leptos::prelude::*;
use std::collections::HashSet;

/// The codes the visitor saved; `None` until the browser has read them
/// (signed out, or not yet). Provided by `App` after the session.
#[derive(Debug, Clone, Copy)]
pub struct Saved {
    codes: RwSignal<Option<HashSet<String>>>,
    #[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
    notice: RwSignal<Notice>,
}

impl Saved {
    /// Whether the codes are known, so a toggle can be drawn.
    #[must_use]
    pub fn ready(self) -> bool {
        self.codes.with(Option::is_some)
    }

    #[must_use]
    pub fn contains(self, code: &str) -> bool {
        self.codes
            .with(|codes| codes.as_ref().is_some_and(|codes| codes.contains(code)))
    }

    pub(super) fn set(self, code: &str, saved: bool) {
        self.codes.update(|codes| {
            if let Some(codes) = codes {
                if saved {
                    codes.insert(code.to_owned());
                } else {
                    codes.remove(code);
                }
            }
        });
    }

    /// Flips `code` now and tells the server; if it refuses, flips it back
    /// and says why.
    pub fn toggle(self, code: &str) {
        let saved = !self.contains(code);
        self.set(code, saved);
        #[cfg(feature = "hydrate")]
        {
            let code = code.to_owned();
            leptos::task::spawn_local(async move {
                if let Err(error) = server_fns::set_saved(code.clone(), saved).await {
                    self.set(&code, !saved);
                    self.notice.set(Notice::Failed(crate::text::explain(
                        &error,
                        crate::text::Action::SetSaved,
                    )));
                }
            });
        }
    }
}

/// Provides [`Saved`], and reads the codes once the visitor is known to be
/// signed in. Needs the session and the notice of `account::provide`.
pub fn provide() {
    let Session(me) = expect_context();
    let ImportNotice(notice) = expect_context();
    let codes = RwSignal::new(None::<HashSet<String>>);
    provide_context(Saved { codes, notice });
    #[cfg(feature = "hydrate")]
    Effect::new(move |asked: Option<bool>| {
        if asked == Some(true) {
            return true;
        }
        if matches!(
            me.get(),
            Some(dfl_types::account::Me {
                signed_in: true,
                ..
            })
        ) {
            leptos::task::spawn_local(async move {
                if let Ok(found) = server_fns::saved_codes().await {
                    codes.set(Some(found.into_iter().collect()));
                }
            });
            return true;
        }
        false
    });
    #[cfg(not(feature = "hydrate"))]
    let _ = me;
}
