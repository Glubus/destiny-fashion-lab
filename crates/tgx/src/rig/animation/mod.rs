//! The guardian's animations: `destiny_player_animation_<name>.js` files
//! from the Destiny 1 CDN, motion capture on the skeleton of
//! [`crate::Skeleton`]. A clip is decoded against that skeleton into the
//! local transform of every bone at every frame.
//!
//! A file holds two bone sets: the static one (one frame, for bones that
//! never move) and the animated one (a frame each). Both name their bones
//! by index through control maps; bones in neither keep their rest pose.

mod clip;
mod file;
mod local;
mod pose;

pub use self::{
    clip::{Clip, FRAME_RATE},
    local::Local,
};
