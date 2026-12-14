//! `POST /Destiny2/Actions/Items/InsertSocketPlugFree/`.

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
}
