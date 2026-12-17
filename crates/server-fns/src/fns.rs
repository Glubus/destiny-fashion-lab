//! The server functions: every call the app makes to the server.
//!
//! Each one is `/rpc/<name>`. Reads are `GET` with flat arguments in the
//! query; everything that changes data is a `POST` of JSON (the default form
//! encoding is one a page of another site can send). A body only forwards to
//! the server's [`Backend`](crate::Backend); it is not compiled for the
//! browser, which gets a stub that calls the route with `fetch`.
//!
//! The session is never an argument: the server reads it from the request.
//! Reads of an account answer `Cache-Control: private, no-store`.

use dfl_types::{
    account::{self, Imported},
    catalog::{CatalogPage, ItemResponse, RandomPool},
    gallery::GalleryPage,
    loadouts::Overview,
    my_outfits,
    outfit::{Class, CreatedOutfit, NewOutfit, Payload, SharedOutfit},
    owned::Inventory,
    query::{catalog::CatalogQuery, gallery::GalleryQuery},
    social::{Comment, Social},
};
use leptos::{
    prelude::server,
    server_fn::codec::{ByteStream, GetUrl, Json, Streaming},
};

use crate::FnError;

/// Calls the method of the same name on the backend of the context, with
/// the request, and gives HTTP errors their status.
#[cfg(feature = "ssr")]
macro_rules! forward {
    (private $method:ident($($arg:expr),*)) => {{
        $crate::backend::no_store();
        forward!($method($($arg),*))
    }};
    ($method:ident($($arg:expr),*)) => {{
        let (backend, who) = $crate::backend::backend()?;
        $crate::backend::respond(backend.$method(&who $(, $arg)*).await)
    }};
}

/// One page of catalog search. An `owned` search is the account's.
///
/// # Errors
/// `Unauthorized` or `OwnedUnavailable` when an `owned` search cannot be
/// answered.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn catalog(query: CatalogQuery) -> Result<CatalogPage, FnError> {
    if query.owned {
        crate::backend::no_store();
    }
    forward!(catalog(query))
}

/// An item's display data and what the viewer loads for it.
///
/// # Errors
/// `NotFound` for a hash the catalog does not have.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn item(hash: u32) -> Result<ItemResponse, FnError> {
    forward!(item(hash))
}

/// Every shader and every non-exotic ornament a random look of `class`
/// can draw, for the browser to draw among locally.
///
/// # Errors
/// Only server failures.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn dice_pool(class: Class) -> Result<RandomPool, FnError> {
    forward!(dice_pool(class))
}

/// One page of the gallery.
///
/// # Errors
/// Only server failures.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn gallery(query: GalleryQuery) -> Result<GalleryPage, FnError> {
    forward!(gallery(query))
}

/// A saved outfit by share code. Reading it this way never counts a view.
///
/// # Errors
/// `NotFound` for an unknown code.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn outfit(code: String) -> Result<SharedOutfit, FnError> {
    forward!(outfit(code))
}

/// The share codes of the outfits the signed-in account saved.
///
/// # Errors
/// `Unauthorized` when signed out.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn saved_codes() -> Result<Vec<String>, FnError> {
    forward!(private saved_codes())
}

/// One page of the outfits the signed-in account saved, newest first.
///
/// # Errors
/// `Unauthorized` when signed out.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn saved_page(page: u64) -> Result<GalleryPage, FnError> {
    forward!(private saved_page(page))
}

/// One page of the outfits the signed-in account made, listed or not.
///
/// # Errors
/// `Unauthorized` when signed out.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn my_outfits_page(page: u64) -> Result<my_outfits::MyOutfitsPage, FnError> {
    forward!(private my_outfits_page(page))
}

/// The share codes of the outfits the signed-in account made.
///
/// # Errors
/// `Unauthorized` when signed out.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn my_outfit_codes() -> Result<Vec<String>, FnError> {
    forward!(private my_outfit_codes())
}

/// Who is signed in, and whether signing in is offered. Signed out and not
/// configured are answers, not errors.
///
/// # Errors
/// Only server failures.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn me() -> Result<account::Me, FnError> {
    forward!(private me())
}

/// The outfit a character of the signed-in account wears.
///
/// # Errors
/// `Unauthorized`, `NotFound` for an unknown character, `BungieUnavailable`.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn character_outfit(id: String) -> Result<Imported, FnError> {
    forward!(private character_outfit(id))
}

/// The outfit of the DIM loadout a pasted link leads to (a `dim.gg` share, or DIM's import page). A `POST` though it changes
/// nothing: a DIM link holds the whole loadout and can outgrow what a query string may carry.
///
/// # Errors
/// `BadRequest` with the reason for a link without a usable loadout, `NotFound` for an unknown share, `DimUnavailable`.
#[server(prefix = "/rpc", input = Json)]
pub async fn import_dim(link: String) -> Result<Imported, FnError> {
    forward!(import_dim(link))
}

/// Every character of the signed-in account with what it wears and its
/// in-game loadouts. Bungie withholding the loadouts is in the answer.
///
/// # Errors
/// `Unauthorized`, `BungieUnavailable`.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn loadouts_overview() -> Result<Overview, FnError> {
    forward!(private loadouts_overview())
}

/// What the signed-in account owns.
///
/// # Errors
/// `Unauthorized` when signed out.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn owned() -> Result<Inventory, FnError> {
    forward!(private owned())
}

/// Saves an outfit and answers its share code.
///
/// # Errors
/// `Unauthorized`, `InvalidOutfit` (with its `errors` by field),
/// `OutfitLimit`, `RateLimited`.
#[server(prefix = "/rpc", input = Json)]
pub async fn save_outfit(outfit: NewOutfit) -> Result<CreatedOutfit, FnError> {
    forward!(save_outfit(outfit))
}

/// Deletes an outfit its author made.
///
/// # Errors
/// `Unauthorized`, `Forbidden` for another's outfit, `NotFound`.
#[server(prefix = "/rpc", input = Json)]
pub async fn delete_outfit(code: String) -> Result<(), FnError> {
    forward!(delete_outfit(code))
}

/// Saves (`saved`) or unsaves an outfit for the signed-in account.
///
/// # Errors
/// `Unauthorized`, `NotFound`.
#[server(prefix = "/rpc", input = Json)]
pub async fn set_saved(code: String, saved: bool) -> Result<(), FnError> {
    forward!(set_saved(code, saved))
}

/// What people say about the outfit with this share code: likes, comments
/// and tags. Open to everyone; what is the visitor's own (`liked`, `mine`,
/// `can_edit_tags`) comes from their session, so the answer is private.
///
/// # Errors
/// `NotFound`.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn outfit_social(code: String) -> Result<Social, FnError> {
    forward!(private outfit_social(code))
}

/// Likes the outfit, or takes the like back; either is fine when already so.
/// The answer is the outfit's social side as it stands then.
///
/// # Errors
/// `Unauthorized`, `NotFound`.
#[server(prefix = "/rpc", input = Json)]
pub async fn set_liked(code: String, liked: bool) -> Result<Social, FnError> {
    forward!(set_liked(code, liked))
}

/// Writes a comment under the outfit. The text is trimmed; it may not be empty, longer than
/// [`COMMENT_MAX_CHARS`](dfl_types::social::COMMENT_MAX_CHARS) characters or hold a banned word.
///
/// # Errors
/// `Unauthorized`, `NotFound`, `BadRequest` (the reason is the description),
/// `RateLimited`.
#[server(prefix = "/rpc", input = Json)]
pub async fn add_comment(code: String, body: String) -> Result<Comment, FnError> {
    forward!(add_comment(code, body))
}

/// Deletes a comment: its author may, and so may the creator of the outfit
/// it is under. A comment that is already gone is fine.
///
/// # Errors
/// `Unauthorized`, `Forbidden`.
#[server(prefix = "/rpc", input = Json)]
pub async fn delete_comment(id: i64) -> Result<(), FnError> {
    forward!(delete_comment(id))
}

/// Sets the tags of an outfit (all of them: the list replaces the old one),
/// which only its creator may. Each is read with
/// [`normalize_tag`](dfl_types::social::normalize_tag); duplicates go; at
/// most [`TAGS_MAX`](dfl_types::social::TAGS_MAX); none may hold a banned
/// word. The answer is the tags as stored.
///
/// # Errors
/// `Unauthorized`, `Forbidden`, `NotFound`, `BadRequest` (the reason is the
/// description).
#[server(prefix = "/rpc", input = Json)]
pub async fn set_tags(code: String, tags: Vec<String>) -> Result<Vec<String>, FnError> {
    forward!(set_tags(code, tags))
}

/// Ends the session and clears its cookie.
///
/// # Errors
/// Only server failures.
#[server(prefix = "/rpc", input = Json)]
pub async fn sign_out() -> Result<(), FnError> {
    let (backend, who) = crate::backend::backend()?;
    let cookie = crate::backend::respond(backend.sign_out(&who).await)?;
    if let Some(cookie) = cookie {
        crate::backend::set_cookie(&cookie);
    }
    Ok(())
}

/// Puts the ornaments and shaders of `payload` on the gear a character of
/// the signed-in account wears now. The answer is a stream of lines, one
/// JSON [`Event`](dfl_types::wear::Event) each: the plan, each change, the
/// end. `code` is the shared outfit it comes from, which counts the wear.
/// With `loadout` (the slot, from 0) the gear is the one of that in-game
/// loadout, equipped first, and the result is saved back into the slot.
///
/// # Errors
/// Before the stream starts: `Unauthorized`, `NotFound`, `BadRequest` for an
/// outfit of another class or an empty loadout slot, `ApplyInProgress`, `BungieUnavailable`. After:
/// the stream ends with an error, which the browser reads as `Cut`.
#[server(prefix = "/rpc", input = Json, output = Streaming)]
pub async fn wear(
    id: String,
    payload: Payload,
    code: Option<String>,
    loadout: Option<usize>,
) -> Result<ByteStream<FnError>, FnError> {
    use futures_util::StreamExt as _;

    let (backend, who) = crate::backend::backend()?;
    let events = crate::backend::respond(backend.wear(&who, id, payload, code, loadout).await)?;
    crate::backend::no_store();
    Ok(ByteStream::new(events.map(|event| {
        event.and_then(|event| crate::backend::event_line(&event))
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dfl_types::{
        catalog::ShaderColor,
        outfit::{Class, Kind, Slot},
        query::gallery::GallerySort,
    };

    /// What `GetUrl` does on both ends: `serde_qs` into the query, and back
    /// with the depth the server reads.
    fn through_the_query<T>(args: &T) -> T
    where
        T: serde::Serialize + serde::de::DeserializeOwned,
    {
        let query = serde_qs::to_string(args).expect("arguments encode");
        serde_qs::Config::new(5, false)
            .deserialize_str(&query)
            .unwrap_or_else(|error| panic!("{query}: {error}"))
    }

    #[test]
    fn a_gallery_query_survives_the_url() {
        for author in [None, Some(7)] {
            for class in [None, Some(Class::Warlock)] {
                let query = GalleryQuery {
                    sort: GallerySort::Popular,
                    class,
                    page: 3,
                    author,
                    tag: Some("iron-banner".to_owned()),
                };
                let back = through_the_query(&Gallery {
                    query: query.clone(),
                });
                assert_eq!(back.query, query);
            }
        }
    }

    #[test]
    fn a_catalog_query_survives_the_url() {
        for (kind, slot, owned, effect, colors, exotic) in [
            (Kind::Armor, Some(Slot::Arms), false, false, &[][..], None),
            (
                Kind::Ornament,
                Some(Slot::Arms),
                false,
                false,
                &[][..],
                Some(false),
            ),
            (Kind::Weapon, None, true, false, &[][..], Some(true)),
            (Kind::Shader, None, false, false, &[][..], None),
            (
                Kind::Shader,
                None,
                false,
                true,
                &[ShaderColor::Blue][..],
                None,
            ),
            (
                Kind::Shader,
                None,
                false,
                false,
                &[ShaderColor::Red, ShaderColor::Black][..],
                None,
            ),
        ] {
            let query = CatalogQuery {
                kind,
                class: Class::Hunter,
                slot,
                text: " Rouge & or=é+[x]%20 ".to_owned(),
                page: 2,
                owned,
                effect,
                colors: colors.to_vec(),
                exotic,
            };
            let back = through_the_query(&Catalog {
                query: query.clone(),
            });
            assert_eq!(back.query, query);
        }
    }

    #[test]
    fn flat_arguments_survive_the_url() {
        assert_eq!(
            through_the_query(&Item {
                hash: 3_224_066_584
            })
            .hash,
            3_224_066_584
        );
        assert_eq!(through_the_query(&SavedPage { page: 12 }).page, 12);
        let code = "aB3 /?&#é".to_owned();
        assert_eq!(through_the_query(&Outfit { code: code.clone() }).code, code);
        assert_eq!(
            through_the_query(&CharacterOutfit {
                id: "2305843009".to_owned()
            })
            .id,
            "2305843009"
        );
        through_the_query(&Me {});
    }
}
