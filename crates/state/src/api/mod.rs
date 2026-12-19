//! What the pages ask of the server: the functions of `server-fns`, called
//! in place during a server render and over `/rpc` in the browser, and the
//! few helpers around them.

mod context;
mod lines;
mod url;

#[cfg(feature = "hydrate")]
mod browser;

#[cfg(feature = "hydrate")]
pub use self::browser::{item, origin, save, wear_outfit};
pub use self::{
    context::{PublicUrl, SessionHint},
    lines::Lines,
    url::icon_url,
};

use crate::text::{Action, explain};
use dfl_types::{
    account::Imported,
    game::ItemId,
    loadouts::LoadoutsStatus,
    outfit::{Label, Payload, SharedOutfit},
};
use leptos::prelude::Resource;
use std::collections::BTreeSet;

/// The names and icons of `items`, for the page that shows them. The
/// catalog answers, never the 3D stage: a page names its items before the
/// stage starts, or when it cannot. What the catalog does not know is left
/// out.
pub async fn labels(items: BTreeSet<ItemId>) -> Vec<(ItemId, Label)> {
    futures_util::future::join_all(
        items
            .into_iter()
            .map(|id| async move { label_of(id).await.map(|label| (id, label)) }),
    )
    .await
    .into_iter()
    .flatten()
    .collect()
}

async fn label_of(id: ItemId) -> Option<Label> {
    // The browser shares its answers with the stage, which wants the same
    // items. Its futures stay on the one thread there is; a resource wants
    // them `Send`.
    #[cfg(all(feature = "hydrate", not(feature = "ssr")))]
    let found = send_wrapper::SendWrapper::new(item(id))
        .await
        .map(|(label, _)| label);
    #[cfg(not(all(feature = "hydrate", not(feature = "ssr"))))]
    let found = server_fns::item(id.hash, id.game)
        .await
        .map(|found| found.label());
    found.ok()
}

/// A saved outfit for the page that shows it. A server render counts a view
/// (once per visitor and hour); the browser reads it without counting.
pub async fn shared_outfit(code: String) -> Option<SharedOutfit> {
    #[cfg(feature = "ssr")]
    let found = server_fns::outfit_for_page(code).await;
    #[cfg(not(feature = "ssr"))]
    let found = server_fns::outfit(code).await;
    found.ok()
}

/// The outfit a share link holds. The server checks it against the catalog
/// when it renders the page; in the browser the link is only decoded:
/// nothing is stored there and the page is the visitor's own.
pub async fn shared_look(link: String) -> Option<Payload> {
    #[cfg(feature = "ssr")]
    {
        server_fns::look_for_page(link).await.ok()
    }
    #[cfg(not(feature = "ssr"))]
    {
        crate::link::decode(&link)
    }
}

/// The site's origin: the server's [`PublicUrl`] when rendering, the address
/// bar's in the browser. A resource, so the page keeps the server's answer
/// when it hydrates.
pub fn site_origin() -> Resource<String> {
    #[cfg(feature = "ssr")]
    let origin = leptos::prelude::use_context::<PublicUrl>()
        .map(|url| url.0)
        .unwrap_or_default();
    #[cfg(all(feature = "hydrate", not(feature = "ssr")))]
    let origin = origin();
    #[cfg(not(any(feature = "ssr", feature = "hydrate")))]
    let origin = String::new();
    Resource::new(
        || (),
        move |()| {
            let origin = origin.clone();
            async move { origin }
        },
    )
}

/// The outfit of a pasted DIM loadout link, as an import.
///
/// # Errors
/// A message for the user: what is wrong with the link, or DIM not answering.
pub async fn import_dim(link: String) -> Result<Imported, String> {
    server_fns::import_dim(link)
        .await
        .map_err(|error| explain(&error, Action::ImportDim))
}

/// For `read_loadout`, in place of a character's id: the character, the most recently played one first, that has a loadout in the slot.
pub const ANY_CHARACTER: &str = "any";

/// Loadout number `index` of a character (of [`ANY_CHARACTER`]), as an import.
///
/// # Errors
/// A message for the user: signed out, Bungie down, the loadout gone.
pub async fn read_loadout(id: &str, index: usize) -> Result<Imported, String> {
    let found = server_fns::loadouts_overview()
        .await
        .map_err(|error| explain(&error, Action::ReadBungie))?;
    if found.status != LoadoutsStatus::Ready {
        return Err(found.status.explanation().to_owned());
    }
    found
        .characters
        .into_iter()
        .find(|owner| {
            (id == ANY_CHARACTER || owner.character.id == id)
                && owner.loadouts.iter().any(|loadout| loadout.index == index)
        })
        .and_then(|owner| {
            owner
                .loadouts
                .into_iter()
                .find(|loadout| loadout.index == index)
        })
        .map(|loadout| Imported {
            payload: loadout.payload,
            skipped: loadout.skipped,
        })
        .ok_or_else(|| "This loadout is not saved in the game any more.".to_owned())
}
