//! One module per Bungie endpoint the client calls: the `impl Client` method
//! and the wire types of its answer.

mod actions;
mod definition;
mod oauth;
mod profile;
mod user;

pub use self::{
    actions::LoadoutIdentifiers,
    definition::{DefinitionInventory, DefinitionSockets, ItemDefinition, SocketEntry},
    oauth::Tokens,
    profile::{
        Character, Holdings, Item, Loadout, LoadoutItem, NO_PLUG, Profile, Socket, Withheld,
    },
    user::{DestinyMembership, Memberships},
};
