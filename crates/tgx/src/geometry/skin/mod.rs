//! Skin weights: which skeleton bones move each vertex (port of
//! `addSkinBufferData`, `parseSkinBuffer` and `assignSkinWeights` from
//! tgxm-loader's `TGXBufferUtilities.js`).
//!
//! A vertex names its bones through the `w` of its position:
//! - `0..=255`: one bone, that index, full weight;
//! - otherwise `w & 0x7ff` (`|w| - 0x800`) picks a group of eight 4-byte
//!   strides in the single-pass skin buffer: two bones when `w` is
//!   positive, four (spread over two strides) when negative.
//!
//! Without a skin buffer, the `blendindices` / `blendweight` vertex
//! attributes, or else the position's `w`, give the bones.

mod assign;
mod buffer;
mod input;
mod weights;

pub use self::weights::Skin;
pub(crate) use self::{assign::assign, buffer::SkinBuffer, input::SkinInput};
