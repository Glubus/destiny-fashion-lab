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

use crate::{account::Session, api::icon_url};
#[cfg(feature = "hydrate")]
use dfl_types::account::Me;
use dfl_types::{
    gallery::Piece,
    game::{Game, ItemId},
    owned::{Inventory, Status},
};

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

    /// The owned hashes, when known, read without subscribing: for what an
    /// event handler asks.
    #[must_use]
    pub fn hashes_untracked(self) -> Option<Arc<HashSet<u32>>> {
        self.hashes.get_untracked()
    }

    /// Whether `item` is known not to be owned: false while ownership is
    /// unknown, and for a Destiny 1 item, which Bungie tells nothing of.
    #[must_use]
    pub fn lacks(self, item: ItemId) -> bool {
        self.lacks_any([item])
    }

    /// Whether any of `items` is known not to be owned (see
    /// [`Self::lacks`]).
    #[must_use]
    pub fn lacks_any(self, items: impl IntoIterator<Item = ItemId>) -> bool {
        self.hashes.with(|owned| {
            owned.as_ref().is_some_and(|owned| {
                items
                    .into_iter()
                    .any(|item| item.game == Game::Destiny2 && !owned.contains(&item.hash))
            })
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
                if let Ok(found) = server_fns::owned().await {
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
    use dfl_types::gallery::Swatch;

    fn piece(hash: Option<u32>, shader: Option<u32>) -> Piece {
        Piece {
            slot: None,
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
}
