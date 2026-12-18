//! The panel that reads a DIM loadout link into the editor.

use glubus_ui::{BarPanel, LinkField};
use leptos::prelude::*;
use state::outfit::Editor;

/// The outfit of the DIM loadout a pasted link leads to, into the editor,
/// in a panel that is shown while `open`.
#[component]
pub(super) fn DimImport(editor: Editor, open: RwSignal<bool>) -> impl IntoView {
    let link = RwSignal::new(String::new());
    let importing = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    #[cfg(feature = "hydrate")]
    let state::account::ImportNotice(notice) = expect_context();
    #[cfg(not(feature = "hydrate"))]
    let _ = editor;
    let import = Callback::new(move |()| {
        #[cfg(feature = "hydrate")]
        {
            importing.set(true);
            error.set(None);
            let text = link.get_untracked();
            leptos::task::spawn_local(async move {
                match state::api::import_dim(text).await {
                    Ok(imported) => {
                        editor.load(&imported.payload);
                        notice.set(state::account::Notice::Imported(imported.skipped));
                        link.set(String::new());
                        open.set(false);
                    }
                    Err(message) => error.set(Some(message)),
                }
                importing.set(false);
            });
        }
    });
    view! {
        <BarPanel open>
            <LinkField
                heading="Import from DIM"
                value=link
                placeholder="dim.gg/… or a DIM loadout link"
                label="DIM loadout link"
                action="Import"
                busy=importing
                error
                on_submit=import
            />
        </BarPanel>
    }
}
