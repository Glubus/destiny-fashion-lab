//! The search box's pause after the last key.

use leptos::prelude::*;

/// How long a search waits after the last key, in milliseconds.
#[cfg(feature = "hydrate")]
const SEARCH_WAIT_MS: i32 = 200;

/// A search box's `on_input` that hands the text to `search` once the typing
/// pauses: one catalog read per search, not one per key.
pub(in crate::editor) fn after_typing(
    search: impl Fn(String) + Clone + Send + Sync + 'static,
) -> Callback<String> {
    let waiting = RwSignal::new(None::<i32>);
    Callback::new(move |value: String| {
        #[cfg(feature = "hydrate")]
        {
            if let Some(timer) = waiting.get_untracked() {
                glubus_ui::clear_timer(timer);
            }
            let search = search.clone();
            let timer = glubus_ui::after(SEARCH_WAIT_MS, move || {
                waiting.set(None);
                search(value);
            });
            waiting.set(Some(timer));
        }
        #[cfg(not(feature = "hydrate"))]
        {
            let _ = waiting;
            search(value);
        }
    })
}
