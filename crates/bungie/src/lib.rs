//! Client of the parts of the Bungie.net API that sign-in, the character
//! import and wearing an outfit in game use: the OAuth token endpoint, the
//! user's Destiny memberships, the Destiny 2 profile, item definitions and
//! the free socket plug insertion. Every call goes to
//! [`Config::base_url`], so tests point it at a local stand-in.

mod client;
mod error;
pub mod limiter;
mod prelude;
mod routes;

pub use self::{
    client::{Client, Config, Credentials},
    error::Error,
    routes::{
        Character, DefinitionInventory, DefinitionSockets, DestinyMembership, Holdings, Item,
        ItemDefinition, Loadout, LoadoutIdentifiers, LoadoutItem, Memberships, NO_PLUG, Profile,
        Socket, SocketEntry, Tokens, Withheld,
    },
};
