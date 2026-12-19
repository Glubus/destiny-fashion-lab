//! Plain data shared by the server and the app: the outfit and the pose, what the API answers, the error body. No behaviour that needs a
//! database, a network or a framework.

pub mod account;
pub mod catalog;
pub mod cdn;
pub mod dim;
pub mod error;
pub mod gallery;
pub mod game;
pub mod glyphs;
pub mod guardian;
pub mod loadouts;
pub mod motion;
pub mod my_outfits;
pub mod outfit;
pub mod owned;
pub mod pose;
pub mod query;
pub mod social;
pub mod wear;
