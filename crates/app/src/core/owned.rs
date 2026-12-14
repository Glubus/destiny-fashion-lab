//! What the signed-in visitor owns: the catalog hashes of the armor,
//! ornaments, shaders and weapons their account can use.
//!
//! Asked once, in the browser, when the session is known (like the saved
//! codes): the pages are the same for everyone when the server renders them,
//! and the marks appear after hydration. Until the answer is `ready` nothing
//! is marked: a signed-out visitor, a Bungie application without the
//! inventory scope or an old server never see every item as missing.

use std::{collections::HashSet, sync::Arc};

use glubus_ui::LookIcon;
use leptos::prelude::*;
use serde::Deserialize;

#[cfg(feature = "hydrate")]
use crate::core::account::Me;
use crate::{
    core::account::Session,
    core::api::{Piece, icon_url},
    core::outfit::Label,
};

/// `GET /api/me/owned`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
pub struct Inventory {
    pub status: Status,
    /// Catalog hashes the account can use, every hash sharing a look
    /// included.
    #[serde(default)]
    pub hashes: Vec<u32>,
}

/// Whether Bungie let the inventory be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
pub enum Status {
    Ready,
    /// The Bungie application lacks the scope to read the inventories.
    NeedsInventoryScope,
    Unavailable,
}

/// The hashes the visitor owns; `None` until they are known (signed out,
/// not yet read, or the inventory is withheld). Provided by `App`.
#[derive(Debug, Clone, Copy)]
pub struct Owned {
    hashes: RwSignal<Option<Arc<HashSet<u32>>>>,
}

impl Owned {
    /// Whether ownership is known, so marks can be drawn.
    #[must_use]
    pub fn ready(self) -> bool {
        self.hashes.with(Option::is_some)
    }

    /// The owned hashes, when known.
    #[must_use]
    pub fn hashes(self) -> Option<Arc<HashSet<u32>>> {
        self.hashes.get()
    }

    /// Whether `hash` is known not to be owned: false while ownership is
    /// unknown.
    #[must_use]
    pub fn lacks(self, hash: u32) -> bool {
        self.hashes
            .with(|owned| owned.as_ref().is_some_and(|owned| !owned.contains(&hash)))
    }

    /// Whether any of `hashes` is known not to be owned.
    #[must_use]
    pub fn lacks_any(self, hashes: impl IntoIterator<Item = u32>) -> bool {
        self.hashes.with(|owned| {
            owned
                .as_ref()
                .is_some_and(|owned| hashes.into_iter().any(|hash| !owned.contains(&hash)))
        })
    }

    #[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
    fn set(self, inventory: Inventory) {
        let owned = (inventory.status == Status::Ready)
            .then(|| Arc::new(inventory.hashes.into_iter().collect::<HashSet<_>>()));
        self.hashes.set(owned);
    }
}

/// Provides [`Owned`], and reads the inventory once the visitor is known to
/// be signed in; signing out forgets it. Needs the session of
/// `account::provide`.
pub fn provide() {
    let Session(me) = expect_context();
    let owned = Owned {
        hashes: RwSignal::new(None),
    };
    provide_context(owned);
    #[cfg(feature = "hydrate")]
    Effect::new(move |asked: Option<bool>| {
        let signed_in = matches!(
            me.get(),
            Some(Me {
                signed_in: true,
                ..
            })
        );
        if signed_in && asked != Some(true) {
            leptos::task::spawn_local(async move {
                if let Ok(found) = crate::core::api::client::owned().await {
                    owned.set(found);
                }
            });
        } else if !signed_in {
            owned.hashes.set(None);
        }
        signed_in
    });
    #[cfg(not(feature = "hydrate"))]
    let _ = me;
}

/// How many pieces and shaders of `look` are known not to be in `owned`.
/// What carries no hash is not counted.
#[must_use]
pub fn missing_count(look: &[Piece], owned: &HashSet<u32>) -> usize {
    let lacks = |hash: Option<u32>| hash.is_some_and(|hash| !owned.contains(&hash));
    look.iter()
        .map(|piece| {
            usize::from(lacks(piece.hash))
                + usize::from(lacks(piece.shader.as_ref().and_then(|shader| shader.hash)))
        })
        .sum()
}

/// Most "Get it" lines a card shows.
const GET_IT_MAX: usize = 3;

/// One "Get it" line of a card: what to write and the tooltip with the
/// name of the item it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetIt {
    pub text: String,
    pub title: String,
}

/// The "Get it" lines of a card holding `things` (hash and label, `None`
/// while the label is not loaded): one per thing known not to be owned
/// whose source is known, at most [`GET_IT_MAX`]. Nothing while `owned` is
/// unknown (signed out).
#[must_use]
pub fn get_it<'a>(
    things: impl IntoIterator<Item = (u32, Option<&'a Label>)>,
    owned: Option<&HashSet<u32>>,
) -> Vec<GetIt> {
    let Some(owned) = owned else {
        return Vec::new();
    };
    things
        .into_iter()
        .filter(|(hash, _)| !owned.contains(hash))
        .filter_map(|(_, label)| {
            let label = label?;
            let source = label
                .source
                .as_deref()
                .filter(|source| !source.is_empty())?;
            Some(GetIt {
                text: format!("Get it: {source}"),
                title: format!("{}: {source}", label.name),
            })
        })
        .take(GET_IT_MAX)
        .collect()
}

/// The icons of `look`, with what is not in `owned` marked missing; with
/// `owned` unknown nothing is.
#[must_use]
pub fn icons(look: &[Piece], owned: Option<&HashSet<u32>>) -> Vec<LookIcon> {
    let lacks = |hash: Option<u32>| {
        owned.is_some_and(|owned| hash.is_some_and(|hash| !owned.contains(&hash)))
    };
    look.iter()
        .map(|piece| LookIcon {
            name: piece.name.clone(),
            icon: piece.icon.as_deref().map(icon_url),
            shader_name: piece.shader.as_ref().map(|shader| shader.name.clone()),
            shader_icon: piece
                .shader
                .as_ref()
                .and_then(|shader| shader.icon.as_deref())
                .map(icon_url),
            missing: lacks(piece.hash),
            shader_missing: lacks(piece.shader.as_ref().and_then(|shader| shader.hash)),
            gone: piece.gone,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::api::Swatch;

    fn label(name: &str, source: Option<&str>) -> Label {
        Label {
            name: name.to_owned(),
            icon: None,
            exotic: false,
            source: source.map(str::to_owned),
            animated: false,
        }
    }

    #[test]
    fn get_it_lines_cover_what_is_not_owned_and_has_a_source() {
        let owned = HashSet::from([1]);
        let helm = label("Helm", Some("Raid: Vault of Glass"));
        let ornament = label("Frost", Some("Eververse"));
        let shader = label("Dye", None);
        let things = [
            (1, Some(&helm)),
            (2, Some(&ornament)),
            (3, Some(&shader)),
            (4, None),
        ];
        // Only the ornament: the helm is owned, the shader has no source,
        // the last label is not loaded.
        assert_eq!(
            get_it(things, Some(&owned)),
            [GetIt {
                text: "Get it: Eververse".to_owned(),
                title: "Frost: Eververse".to_owned(),
            }]
        );
        // Signed out (or the inventory withheld): nothing.
        assert!(get_it(things, None).is_empty());
        // Everything owned: nothing.
        assert!(get_it(things, Some(&HashSet::from([1, 2, 3, 4]))).is_empty());
    }

    #[test]
    fn get_it_shows_three_lines_at_most_and_skips_empty_sources() {
        let blank = label("Blank", Some(""));
        let labels: Vec<Label> = (0..5)
            .map(|n| label(&format!("Item {n}"), Some("Somewhere")))
            .collect();
        let owned = HashSet::new();
        let things = std::iter::once((9, Some(&blank))).chain(
            labels
                .iter()
                .zip(0..)
                .map(|(label, hash)| (hash, Some(label))),
        );
        let lines = get_it(things, Some(&owned));
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].title, "Item 0: Somewhere");
    }

    fn piece(hash: Option<u32>, shader: Option<u32>) -> Piece {
        Piece {
            name: "Piece".to_owned(),
            icon: Some("/p.jpg".to_owned()),
            shader: shader.map(|hash| Swatch {
                name: "Shader".to_owned(),
                icon: None,
                hash: Some(hash),
            }),
            hash,
            gone: false,
        }
    }

    #[test]
    fn counts_the_pieces_and_shaders_not_owned_and_skips_what_has_no_hash() {
        let owned = HashSet::from([1, 10]);
        let look = [
            piece(Some(1), Some(10)),
            piece(Some(2), Some(10)),
            piece(Some(3), Some(11)),
            piece(None, None),
        ];
        assert_eq!(missing_count(&look, &owned), 3);
        assert_eq!(missing_count(&look[..1], &owned), 0);
        assert_eq!(missing_count(&[], &owned), 0);
    }

    #[test]
    fn nothing_is_marked_while_ownership_is_unknown() {
        let look = [piece(Some(2), Some(11))];
        let unknown = icons(&look, None);
        assert!(!unknown[0].missing && !unknown[0].shader_missing);
        let owned = HashSet::from([11]);
        let known = icons(&look, Some(&owned));
        assert!(known[0].missing && !known[0].shader_missing);
        assert_eq!(
            known[0].icon.as_deref(),
            Some("https://www.bungie.net/p.jpg")
        );
    }

    #[test]
    fn only_a_ready_inventory_counts() {
        let ready: Inventory =
            serde_json::from_str(r#"{"status":"ready","hashes":[1,2]}"#).expect("ready");
        assert_eq!((ready.status, ready.hashes.len()), (Status::Ready, 2));
        let withheld: Inventory =
            serde_json::from_str(r#"{"status":"needs_inventory_scope","hashes":[]}"#)
                .expect("withheld");
        assert_eq!(withheld.status, Status::NeedsInventoryScope);
    }
}
