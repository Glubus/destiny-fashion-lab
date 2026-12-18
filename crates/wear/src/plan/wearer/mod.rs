//! Deciding, from the gear a character wears, what each slot of an outfit
//! gets.

mod ornament;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use bungie::{Character, Item, ItemDefinition, Profile, Socket};
use catalog::items::{self, Kind, Slot};
use wardrobe::{
    character_outfit::{DEFAULT_SHADER, KINETIC_BUCKET},
    outfits::Payload,
};

use crate::{
    outcome::{Outcome, Target},
    plan::{
        Insert, Plan, Planned, PlannedPart,
        sockets::{CosmeticSockets, DEFAULT_ORNAMENTS},
    },
};

/// What the base look is called in reports.
const DEFAULT_ORNAMENT_NAME: &str = "Default ornament";

/// An equipped item and what Bungie says of it.
struct Equipped<'a> {
    item_hash: u32,
    instance: &'a str,
    definition: &'a ItemDefinition,
    sockets: &'a [Socket],
}

impl Equipped<'_> {
    fn plug_in(&self, socket: usize) -> Option<u32> {
        self.sockets.get(socket)?.plug_hash
    }

    fn insert(&self, socket: usize, plug: u32) -> Plan {
        Plan::Insert(Insert {
            instance: self.instance.to_owned(),
            socket,
            plug,
        })
    }
}

/// What a character wears, and the catalog to judge the outfit's plugs by.
pub struct Wearer<'a> {
    pub profile: &'a Profile,
    pub character: &'a Character,
    pub catalog: &'a HashMap<u32, items::Model>,
}

impl Wearer<'_> {
    /// Plans every slot of `payload`: the armor slots in slot order, then
    /// the weapon.
    pub async fn plan_payload(&self, client: &bungie::Client, payload: &Payload) -> Vec<Planned> {
        let mut planned = Vec::new();
        for (&slot, piece) in &payload.slots {
            planned.push(
                self.plan(
                    client,
                    Target::Armor(slot),
                    Some(piece.item),
                    piece.ornament,
                    piece.shader,
                )
                .await,
            );
        }
        if let Some(weapon) = &payload.weapon {
            planned.push(
                self.plan(client, Target::Weapon, None, None, weapon.shader)
                    .await,
            );
        }
        planned
    }

    fn equipped(&self, target: Target) -> Option<&Item> {
        self.profile
            .equipment(&self.character.character_id)
            .iter()
            .find(|item| match target {
                Target::Armor(slot) => Slot::from_bucket(item.bucket_hash) == Some(slot),
                Target::Weapon => item.bucket_hash == KINETIC_BUCKET,
            })
    }

    /// Decides what to do for `target`: asks Bungie for the definition of
    /// the equipped item (its sockets). `piece`, `ornament` and `shader` are
    /// what the outfit holds there (see [`Self::plan_ornament`]); no shader
    /// restores the default one.
    async fn plan(
        &self,
        client: &bungie::Client,
        target: Target,
        piece: Option<u32>,
        ornament: Option<u32>,
        shader: Option<u32>,
    ) -> Planned {
        let worn = self.equipped(target);
        let ornament_name = matches!(target, Target::Armor(_)).then(|| {
            self.name_of(
                self.wanted_ornament(piece, ornament, worn.map(|item| item.item_hash)),
                DEFAULT_ORNAMENT_NAME,
            )
        });
        let shader_name = self.name_of(shader, "Default shader");
        let named = |ornament: Option<Plan>, shader: Plan| Planned {
            target,
            ornament: ornament_name
                .clone()
                .zip(ornament)
                .map(|(name, plan)| PlannedPart { name, plan }),
            shader: PlannedPart {
                name: shader_name.clone(),
                plan: shader,
            },
        };
        let all_skipped = |why: &str| named(Some(Plan::skip(why)), Plan::skip(why));
        let Some(item) = worn else {
            return all_skipped("nothing is equipped in this slot");
        };
        let Some(instance) = item.item_instance_id.as_deref() else {
            return all_skipped("the equipped item cannot be changed");
        };
        let definition = match client.item_definition(item.item_hash).await {
            Ok(definition) => definition,
            Err(err) => {
                tracing::warn!(%err, item = item.item_hash, "reading an equipped item's definition");
                return all_skipped("Bungie did not describe the equipped item, try again");
            }
        };
        let equipped = Equipped {
            item_hash: item.item_hash,
            instance,
            definition: &definition,
            sockets: self.profile.sockets(instance),
        };
        let found = CosmeticSockets::find(&definition.sockets.socket_entries);
        named(
            match target {
                Target::Armor(slot) => {
                    Some(self.plan_ornament(slot, piece, ornament, &equipped, &found))
                }
                Target::Weapon => None,
            },
            self.plan_shader(shader, &equipped, &found),
        )
    }

    /// The catalog name of `hash`, `default` for none (or a default plug).
    fn name_of(&self, hash: Option<u32>, default: &str) -> String {
        match hash {
            Some(hash) if !DEFAULT_ORNAMENTS.contains(&hash) && hash != DEFAULT_SHADER => self
                .catalog
                .get(&hash)
                .map_or_else(|| format!("Item {hash}"), |item| item.name.clone()),
            _ => default.to_owned(),
        }
    }

    fn plan_shader(&self, wish: Option<u32>, equipped: &Equipped, found: &CosmeticSockets) -> Plan {
        let Some(socket) = &found.shader else {
            return Plan::skip("this item has no shader socket");
        };
        let hash = match wish {
            None => DEFAULT_SHADER,
            Some(hash) => {
                let known = self
                    .catalog
                    .get(&hash)
                    .is_some_and(|plug| plug.kind == Kind::Shader.as_str());
                if !known {
                    return Plan::skip("this shader is not in the catalog");
                }
                hash
            }
        };
        let current = equipped.plug_in(socket.index);
        if current == Some(hash) {
            return Plan::Settled(Outcome::AlreadyInPlace);
        }
        // Bungie lets a shader be replaced whether or not the player has
        // it in their collection, and one that is not cannot be put back:
        // leave it be.
        if let (Some(current), Some(set)) = (current, socket.plug_set)
            && current != DEFAULT_SHADER
            && self
                .profile
                .plug_unlocked(&self.character.character_id, set, current)
                == Some(false)
        {
            return Plan::skip(
                "the shader worn now is not in your collection: replacing it would lose it for good",
            );
        }
        equipped.insert(socket.index, hash)
    }
}
