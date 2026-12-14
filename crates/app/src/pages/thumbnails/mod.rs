#[cfg(feature = "hydrate")]
mod browser;
mod cache;
mod queue;
mod stance;

pub use self::stance::{Stance, stance_token};

#[cfg(test)]
mod fixtures;

use crate::core::outfit::Payload;
use glubus_ui::{Portrait, ShareState};
use leptos::prelude::*;

/// Bump when what a render looks like changes (camera, pose, size, lights):
/// the pictures kept by earlier versions are never shown again.
#[cfg(any(feature = "hydrate", test))]
const RENDER_VERSION: u32 = 3;

/// The portrait of the guardian wearing `payload`, `Pending` until the
/// browser has made or found it. Call it where the card is made: the picture
/// is forgotten (and its render skipped, if not started) with the card.
#[must_use]
pub fn portrait(payload: &Payload) -> Signal<Portrait> {
    #[cfg(feature = "hydrate")]
    {
        let out = RwSignal::new(Portrait::Pending);
        let id = browser::request(payload.clone(), out);
        on_cleanup(move || browser::forget(id));
        out.into()
    }
    #[cfg(not(feature = "hydrate"))]
    {
        let _ = payload;
        Signal::stored(Portrait::Pending)
    }
}

/// A card's share button: what it calls and what it shows.
pub struct Sharing {
    pub press: Callback<()>,
    pub state: Signal<ShareState>,
}

/// The share button of a card for `payload`, named `name` when saved: the
/// first press saves it as an unlisted outfit (once per browser) and shares
/// its link, the next ones share it again.
#[must_use]
pub fn sharing(name: &str, payload: &Payload) -> Sharing {
    #[cfg(feature = "hydrate")]
    {
        let state = RwSignal::new(ShareState::Idle);
        let (name, payload) = (name.to_owned(), payload.clone());
        Sharing {
            press: Callback::new(move |()| browser::share(name.clone(), payload.clone(), state)),
            state: state.into(),
        }
    }
    #[cfg(not(feature = "hydrate"))]
    {
        let _ = (name, payload);
        Sharing {
            press: Callback::new(|()| {}),
            state: Signal::stored(ShareState::Idle),
        }
    }
}

/// Stops the renders and frees the scene and the pictures: the page that
/// asked for them is gone.
pub fn stop() {
    #[cfg(feature = "hydrate")]
    browser::stop();
}
