//! The game's own materials of gear parts: their pixel shaders, translated
//! from DXBC to GLSL ES offline, with each part's textures, constant
//! buffer and TFX program. The TGX files only name the textures.
//!
//! A table comes in a binary file extracted from the game:
//!
//! ```text
//! "D2FX", u32 version (1)
//! u32 count, then per shader: u32 DXBC tag, u32 length, GLSL source
//! u32 count, then per part:
//!     u32 pattern, u32 start index, u32 index count,
//!     u8 stage, u8 texture count, u16 shader index,
//!     u16 constant count, u16 code length, u16 program constant count,
//!     per texture: u8 register, u8 flags (bit 0: sRGB),
//!     constants (4 × f32 each), code, program constants (4 × f32 each)
//! u32 count, then per dye: u32 investment hash, 4 × f32
//! ```
//!
//! all little endian. The textures come in the order of the part's
//! [`crate::Part::static_textures`].
//!
//! A shader reads its material constants from `cb0`, the dyes of the
//! item from `cb7` ([`dye_constants`]) and the view from `cb12` and
//! `cb13`; texture register `tN` is the effect texture of that register,
//! the item's plates below 4 and the dyes' detail textures from 4 to 9.

mod dye;
mod part;
mod reader;
mod table;
#[cfg(test)]
mod tests;

pub use dye::{DYE_CONSTANTS, dye_constants};
pub use part::{Effect, EffectStage, EffectTexture};
pub use table::EffectTable;
