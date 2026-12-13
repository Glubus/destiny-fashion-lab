//! The guardian rig: skeleton and animations from the Destiny 1 CDN.

mod animation;
mod quaternion;
mod skeleton;

pub use self::{
    animation::{Clip, FRAME_RATE, Local},
    skeleton::{Bone, Skeleton},
};
