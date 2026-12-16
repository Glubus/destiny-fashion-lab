//! `POST /Destiny2/Actions/Items/InsertSocketPlugFree/` and the in-game
//! loadout actions under `/Destiny2/Actions/Loadouts/`.

use super::profile::Loadout;
use crate::prelude::*;

impl Client {
    /// Puts a free plug (a shader, an ornament) into a socket of an item
    /// instance of a character: `POST /Destiny2/Actions/Items/InsertSocketPlugFree/`.
    /// Needs the scope "Move or equip Destiny items"; the character must be
    /// in orbit, a social space or offline.
    ///
    /// # Errors
    /// [`Error`]: see [`Error::is_missing_scope`] and [`Error::throttled`].
    pub async fn insert_socket_plug_free(
        &self,
        access_token: &str,
        membership: (i32, &str),
        character_id: &str,
        item_instance_id: &str,
        socket_index: usize,
        plug_item_hash: u32,
    ) -> Result<(), Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Request<'a> {
            plug: PlugEntry,
            item_id: &'a str,
            character_id: &'a str,
            membership_type: i32,
        }
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct PlugEntry {
            socket_index: usize,
            /// `DestinySocketArrayType.Default`.
            socket_array_type: u8,
            plug_item_hash: u32,
        }
        let request = HTTP
            .post(format!(
                "{}/Platform/Destiny2/Actions/Items/InsertSocketPlugFree/",
                self.base_url
            ))
            .json(&Request {
                plug: PlugEntry {
                    socket_index,
                    socket_array_type: 0,
                    plug_item_hash,
                },
                item_id: item_instance_id,
                character_id,
                membership_type: membership.0,
            });
        let _: serde::de::IgnoredAny = self.send(request, access_token).await?;
        Ok(())
    }

    /// Equips the in-game loadout slot `index` of a character:
    /// `POST /Destiny2/Actions/Loadouts/EquipLoadout/`. Needs the scope
    /// "Move or equip Destiny items"; the character must be in orbit, a
    /// social space or offline.
    ///
    /// # Errors
    /// [`Error`]: see [`Error::is_missing_scope`] and [`Error::throttled`].
    pub async fn equip_loadout(
        &self,
        access_token: &str,
        membership: (i32, &str),
        character_id: &str,
        index: usize,
    ) -> Result<(), Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Request<'a> {
            loadout_index: usize,
            character_id: &'a str,
            membership_type: i32,
        }
        let request = HTTP
            .post(format!(
                "{}/Platform/Destiny2/Actions/Loadouts/EquipLoadout/",
                self.base_url
            ))
            .json(&Request {
                loadout_index: index,
                character_id,
                membership_type: membership.0,
            });
        let _: serde::de::IgnoredAny = self.send(request, access_token).await?;
        Ok(())
    }

    /// Saves what a character wears now into the in-game loadout slot
    /// `index`, under the name, icon and color given:
    /// `POST /Destiny2/Actions/Loadouts/SnapshotLoadout/`. Needs the scope
    /// "Move or equip Destiny items"; the character must be in orbit, a
    /// social space or offline.
    ///
    /// # Errors
    /// [`Error`]: see [`Error::is_missing_scope`] and [`Error::throttled`].
    pub async fn snapshot_loadout(
        &self,
        access_token: &str,
        membership: (i32, &str),
        character_id: &str,
        index: usize,
        identifiers: LoadoutIdentifiers,
    ) -> Result<(), Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Request<'a> {
            color_hash: u32,
            icon_hash: u32,
            name_hash: u32,
            loadout_index: usize,
            character_id: &'a str,
            membership_type: i32,
        }
        let request = HTTP
            .post(format!(
                "{}/Platform/Destiny2/Actions/Loadouts/SnapshotLoadout/",
                self.base_url
            ))
            .json(&Request {
                color_hash: identifiers.color_hash,
                icon_hash: identifiers.icon_hash,
                name_hash: identifiers.name_hash,
                loadout_index: index,
                character_id,
                membership_type: membership.0,
            });
        let _: serde::de::IgnoredAny = self.send(request, access_token).await?;
        Ok(())
    }
}

/// The name, icon and color a loadout slot shows, as the hashes of their
/// definitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadoutIdentifiers {
    pub name_hash: u32,
    pub color_hash: u32,
    pub icon_hash: u32,
}

impl From<&Loadout> for LoadoutIdentifiers {
    fn from(loadout: &Loadout) -> Self {
        Self {
            name_hash: loadout.name_hash,
            color_hash: loadout.color_hash,
            icon_hash: loadout.icon_hash,
        }
    }
}
