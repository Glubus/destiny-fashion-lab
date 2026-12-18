//! Sharing the outfit: its address, and the panel of sites to post it to.

use glubus_ui::{ActionButton, BarPanel, Chip, ChipRow};
use leptos::prelude::*;
use state::outfit::Editor;

/// The address of the page that shows `payload` from its link alone, for
/// sharing an outfit that is not stored.
fn look_href(payload: &dfl_types::outfit::Payload) -> String {
    let path = format!("/look/{}", state::link::encode(payload));
    #[cfg(feature = "hydrate")]
    {
        format!("{}{path}", state::api::origin())
    }
    #[cfg(not(feature = "hydrate"))]
    {
        path
    }
}

/// The address of the page, for sharing.
fn current_href() -> String {
    #[cfg(feature = "hydrate")]
    {
        web_sys::window()
            .and_then(|window| window.location().href().ok())
            .unwrap_or_default()
    }
    #[cfg(not(feature = "hydrate"))]
    {
        String::new()
    }
}

/// What a share points at: a stored outfit (`stored`) shares its own page;
/// any other, the link that holds it.
pub(super) fn share_href(editor: Editor, stored: bool) -> String {
    if stored {
        current_href()
    } else {
        look_href(&editor.payload())
    }
}

/// The panel, while `open`, of a button that copies the address `href` gives
/// and the sites that post it with `text`. Offered only when `shown`.
#[component]
pub(super) fn SharePanel(
    open: RwSignal<bool>,
    shown: Signal<bool>,
    href: Callback<(), String>,
    text: StoredValue<String>,
) -> impl IntoView {
    let copied = RwSignal::new(false);
    let copy = Callback::new(move |()| {
        #[cfg(feature = "hydrate")]
        if let Some(window) = web_sys::window() {
            let _ = window.navigator().clipboard().write_text(&href.run(()));
            copied.set(true);
        }
    });
    view! {
        <Show when=move || shown.get()>
            <BarPanel open>
                {move || {
                    open.get()
                        .then(|| {
                            let href = href.run(());
                            let sites = crate::editor::share::links(&href, &text.get_value())
                                .into_iter()
                                .map(|site| {
                                    view! {
                                        <Chip href=site.href external=true>
                                            {site.label}
                                        </Chip>
                                    }
                                })
                                .collect_view();
                            view! {
                                <ActionButton on_press=copy>
                                    {move || if copied.get() { "Link copied" } else { "Copy link" }}
                                </ActionButton>
                                <ChipRow>{sites}</ChipRow>
                            }
                        })
                }}
            </BarPanel>
        </Show>
    }
}
