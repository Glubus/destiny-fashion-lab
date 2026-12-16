//! `GET /Destiny2/{type}/Profile/{id}/`: the profile and its components.

mod character;
mod component;
mod holdings;
mod item;
mod loadout;
mod socket;

use std::collections::HashMap;

use crate::prelude::*;

pub use self::{
    character::Character,
    component::Withheld,
    holdings::Holdings,
    item::Item,
    loadout::{Loadout, LoadoutItem, NO_PLUG},
    socket::Socket,
};
use self::{
    component::{Component, ItemComponents},
    holdings::{COLLECTIBLE_NOT_ACQUIRED, Collectibles, PlugSets},
    item::ItemList,
    loadout::Loadouts,
};

/// The components of `GET /Destiny2/{type}/Profile/{id}/` that were asked
/// for; the others are absent.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// 200.
    characters: Option<Component<HashMap<String, Character>>>,
    /// 205.
    character_equipment: Option<Component<HashMap<String, ItemList>>>,
    /// 201: what the character carries, not worn.
    character_inventories: Option<Component<HashMap<String, ItemList>>>,
    /// 102: the vault and the other items of the account.
    profile_inventory: Option<Component<ItemList>>,
    /// 206.
    character_loadouts: Option<Component<HashMap<String, Loadouts>>>,
    /// Comes with 305: the profile-wide plug sets (shaders, ornaments the
    /// account unlocked).
    profile_plug_sets: Option<Component<PlugSets>>,
    /// Comes with 305: the plug sets of each character.
    character_plug_sets: Option<Component<HashMap<String, PlugSets>>>,
    /// 305 lives under `itemComponents.sockets`.
    item_components: Option<ItemComponents>,
    /// 800: the collectibles of the account.
    profile_collectibles: Option<Component<Collectibles>>,
    /// 800: the collectibles that depend on the character.
    character_collectibles: Option<Component<HashMap<String, Collectibles>>>,
}

impl Profile {
    /// The characters, most recently played first. Empty when the profile
    /// is private.
    #[must_use]
    pub fn characters(&self) -> Vec<&Character> {
        let mut list: Vec<&Character> = self
            .characters
            .as_ref()
            .and_then(|c| c.data.as_ref())
            .map(|data| data.values().collect())
            .unwrap_or_default();
        list.sort_by(|a, b| {
            b.date_last_played
                .cmp(&a.date_last_played)
                .then_with(|| a.character_id.cmp(&b.character_id))
        });
        list
    }

    #[must_use]
    pub fn character(&self, id: &str) -> Option<&Character> {
        self.characters
            .as_ref()?
            .data
            .as_ref()?
            .get(id)
            .filter(|c| c.character_id == id)
    }

    /// What the character wears and holds.
    #[must_use]
    pub fn equipment(&self, character_id: &str) -> &[Item] {
        self.character_equipment
            .as_ref()
            .and_then(|c| c.data.as_ref())
            .and_then(|data| data.get(character_id))
            .map_or(&[], |e| e.items.as_slice())
    }

    /// The saved in-game loadouts of the character, with their slot number
    /// (the position among the character's loadout slots).
    ///
    /// Resolving the instances of a loadout needs the character's
    /// inventory and the vault too, so all three components must be
    /// readable.
    ///
    /// # Errors
    /// [`Withheld`] when one of components 206, 201 and 102 is.
    pub fn saved_loadouts(&self, character_id: &str) -> Result<Vec<(usize, &Loadout)>, Withheld> {
        let loadouts = Component::read(self.character_loadouts.as_ref())?;
        Component::read(self.character_inventories.as_ref())?;
        Component::read(self.profile_inventory.as_ref())?;
        Ok(loadouts
            .get(character_id)
            .map(|c| c.loadouts.as_slice())
            .unwrap_or_default()
            .iter()
            .enumerate()
            .filter(|(_, loadout)| loadout.is_saved())
            .collect())
    }

    /// The loadout slot `index` of the character, saved or not.
    ///
    /// # Errors
    /// [`Withheld`] when component 206 is.
    pub fn loadout(&self, character_id: &str, index: usize) -> Result<Option<&Loadout>, Withheld> {
        let loadouts = Component::read(self.character_loadouts.as_ref())?;
        Ok(loadouts
            .get(character_id)
            .and_then(|c| c.loadouts.get(index)))
    }

    /// The item of an instance id among what the character wears, carries,
    /// and the vault.
    #[must_use]
    pub fn item_of_instance(&self, character_id: &str, instance_id: &str) -> Option<&Item> {
        let worn = self.equipment(character_id).iter();
        let carried = self
            .character_inventories
            .as_ref()
            .and_then(|c| c.data.as_ref())
            .and_then(|data| data.get(character_id))
            .map_or(&[][..], |list| list.items.as_slice())
            .iter();
        let vault = self
            .profile_inventory
            .as_ref()
            .and_then(|c| c.data.as_ref())
            .map_or(&[][..], |list| list.items.as_slice())
            .iter();
        worn.chain(carried)
            .chain(vault)
            .find(|item| item.item_instance_id.as_deref() == Some(instance_id))
    }

    /// Whether the player has unlocked `plug_hash` among the plugs of the
    /// plug set `set_hash` (the profile's and the character's), `None`
    /// when the profile has no plug-set data to tell.
    #[must_use]
    pub fn plug_unlocked(&self, character_id: &str, set_hash: u32, plug_hash: u32) -> Option<bool> {
        let profile = self
            .profile_plug_sets
            .as_ref()
            .and_then(|c| c.data.as_ref());
        let character = self
            .character_plug_sets
            .as_ref()
            .and_then(|c| c.data.as_ref())
            .and_then(|data| data.get(character_id));
        if profile.is_none() && character.is_none() {
            return None;
        }
        let key = set_hash.to_string();
        let unlocked = [profile, character]
            .into_iter()
            .flatten()
            .filter_map(|sets| sets.plugs.get(&key))
            .flatten()
            .any(|plug| plug.plug_item_hash == plug_hash && plug.enabled);
        Some(unlocked)
    }

    /// Everything the account owns that the profile lists: the items of the
    /// vault, of the inventory and worn by each character (102, 201, 205),
    /// the plugs its plug sets mark `enabled` (305: the profile's and each
    /// character's) and the collectibles whose state is not "not acquired"
    /// (800).
    ///
    /// # Errors
    /// [`Withheld`] when the vault or an inventory is: without them the
    /// answer would look like an empty account. Plug sets and collectibles
    /// that are absent just add nothing.
    pub fn holdings(&self) -> Result<Holdings, Withheld> {
        let vault = Component::read(self.profile_inventory.as_ref())?;
        let carried = Component::read(self.character_inventories.as_ref())?;
        let worn = Component::read(self.character_equipment.as_ref())?;
        let lists = std::iter::once(vault)
            .chain(carried.values())
            .chain(worn.values());
        let mut items: Vec<u32> = lists
            .flat_map(|list| list.items.iter().map(|item| item.item_hash))
            .collect();

        let profile_sets = self
            .profile_plug_sets
            .as_ref()
            .and_then(|c| c.data.as_ref());
        let character_sets = self
            .character_plug_sets
            .as_ref()
            .and_then(|c| c.data.as_ref())
            .into_iter()
            .flat_map(HashMap::values);
        items.extend(
            profile_sets
                .into_iter()
                .chain(character_sets)
                .flat_map(|sets| sets.plugs.values().flatten())
                .filter(|plug| plug.enabled)
                .map(|plug| plug.plug_item_hash),
        );

        let profile_collectibles = self
            .profile_collectibles
            .as_ref()
            .and_then(|c| c.data.as_ref());
        let character_collectibles = self
            .character_collectibles
            .as_ref()
            .and_then(|c| c.data.as_ref())
            .into_iter()
            .flat_map(HashMap::values);
        let collectibles = profile_collectibles
            .into_iter()
            .chain(character_collectibles)
            .flat_map(|set| set.collectibles.iter())
            .filter(|(_, c)| c.state & COLLECTIBLE_NOT_ACQUIRED == 0)
            .filter_map(|(hash, _)| hash.parse().ok())
            .collect();
        Ok(Holdings {
            items,
            collectibles,
        })
    }

    /// The sockets of an item instance.
    #[must_use]
    pub fn sockets(&self, instance_id: &str) -> &[Socket] {
        self.item_components
            .as_ref()
            .and_then(|c| c.sockets.as_ref())
            .and_then(|c| c.data.as_ref())
            .and_then(|data| data.get(instance_id))
            .map_or(&[], |s| s.sockets.as_slice())
    }
}

impl Client {
    /// The profile components listed in `components` (`200,205,305`).
    ///
    /// # Errors
    /// [`Error`].
    pub async fn profile(
        &self,
        access_token: &str,
        membership: (i32, &str),
        components: &str,
    ) -> Result<Profile, Error> {
        let (kind, id) = membership;
        self.api(
            format!("/Platform/Destiny2/{kind}/Profile/{id}/?components={components}"),
            access_token,
        )
        .await
    }
}
