//! What the site's visitors keep: shared outfits and who saved them, the
//! gear an account owns, and the in-game loadouts and look of a character.

pub mod character_loadouts;
pub mod character_outfit;
pub mod loadouts_overview;
pub mod outfit_wear_counts;
pub mod outfits;
pub mod owned;
pub mod saved_outfits;

mod error;
mod page;

pub use error::{Error, Field, OutfitError};
