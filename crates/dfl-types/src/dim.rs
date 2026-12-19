//! An outfit's fashion as DIM (Destiny Item Manager) takes it: a loadout with no items whose `parameters.modsByBucket` lists, for each armor
//! bucket, the plugs DIM puts on whatever is equipped there. DIM opens it from [`LOADOUT_URL`] and applies it without equipping anything.

use crate::{game::Game, outfit::Payload};
use serde_json::{Map, Value, json};

/// DIM's import page; the loadout follows as percent-encoded JSON.
pub const LOADOUT_URL: &str = "https://app.destinyitemmanager.com/loadouts?loadout=";

/// The loadout carrying `payload`'s fashion, named `name`.
///
/// A slot sends its shader and its ornament, those it has: the equipped piece keeps whatever the outfit leaves out. The weapon is left
/// out: DIM applies fashion-only loadouts to armor alone, and so is a Destiny 1 piece, which DIM does not know (the editor says so).
#[must_use]
pub fn fashion_loadout(payload: &Payload, name: &str) -> Value {
    let mods_by_bucket: Map<String, Value> = payload
        .slots
        .iter()
        .filter(|(_, piece)| piece.game == Game::Destiny2)
        .filter_map(|(slot, piece)| {
            let plugs: Vec<u32> = piece.shader.into_iter().chain(piece.ornament).collect();
            (!plugs.is_empty()).then(|| (slot.bucket().to_string(), json!(plugs)))
        })
        .collect();
    json!({
        // DIM gives an imported loadout an id of its own.
        "id": "d2fl",
        "name": name,
        "classType": payload.class.destiny_class(),
        "equipped": [],
        "unequipped": [],
        "parameters": { "modsByBucket": mods_by_bucket },
    })
}

/// The DIM address that opens [`fashion_loadout`].
#[must_use]
pub fn fashion_url(payload: &Payload, name: &str) -> String {
    format!(
        "{LOADOUT_URL}{}",
        encode_component(&fashion_loadout(payload, name).to_string())
    )
}

/// Percent-encodes a query string value.
#[must_use]
pub fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outfit::{Body, Class, Piece, Slot};
    use std::collections::BTreeMap;

    fn payload(slots: BTreeMap<Slot, Piece>) -> Payload {
        Payload {
            v: 1,
            class: Class::Hunter,
            body: Body::Female,
            slots,
            weapon: None,
            pose: None,
            animation: None,
        }
    }

    #[test]
    fn sends_each_slot_the_plugs_it_has() {
        let slots = BTreeMap::from([
            (
                Slot::Helmet,
                Piece {
                    item: 10,
                    ornament: Some(11),
                    shader: Some(12),
                    game: Game::Destiny2,
                },
            ),
            (
                Slot::Arms,
                Piece {
                    item: 20,
                    ornament: None,
                    shader: Some(22),
                    game: Game::Destiny2,
                },
            ),
            (
                Slot::Chest,
                Piece {
                    item: 30,
                    ornament: None,
                    shader: None,
                    game: Game::Destiny2,
                },
            ),
            // DIM knows nothing of Destiny 1: its shader is not sent.
            (
                Slot::Legs,
                Piece {
                    item: 40,
                    ornament: None,
                    shader: Some(42),
                    game: Game::Destiny1,
                },
            ),
        ]);
        let loadout = fashion_loadout(&payload(slots), "Frost");
        assert_eq!(loadout["classType"], 1);
        assert_eq!(loadout["equipped"], json!([]));
        assert_eq!(
            loadout["parameters"]["modsByBucket"],
            json!({ "3448274439": [12, 11], "3551918588": [22] })
        );
    }

    #[test]
    fn the_url_carries_the_loadout_as_one_query_value() {
        let url = fashion_url(&payload(BTreeMap::new()), "A & B");
        let encoded = url.strip_prefix(LOADOUT_URL).expect("DIM's import page");
        assert!(
            encoded
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.~%".contains(&byte))
        );
        assert!(encoded.contains("A%20%26%20B"));
    }

    #[test]
    fn encodes_reserved_and_non_ascii_bytes() {
        assert_eq!(encode_component("a b/é"), "a%20b%2F%C3%A9");
    }
}
