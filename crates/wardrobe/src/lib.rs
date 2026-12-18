//! What the site's visitors keep: shared outfits and who saved them, the
//! gear an account owns, and the in-game loadouts and look of a character.

pub mod character_loadouts;
pub mod character_outfit;
pub mod dim_loadout;
pub mod loadouts_overview;
pub mod moderation;
pub mod outfit_comments;
pub mod outfit_likes;
pub mod outfit_tags;
pub mod outfit_wear_counts;
pub mod outfits;
pub mod owned;
pub mod saved_outfits;

mod error;
#[cfg(test)]
mod test_support;

pub use error::{Error, Field, OutfitError};
