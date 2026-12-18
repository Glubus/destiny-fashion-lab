//! The pages of the signed-in visitor (their loadouts, outfits and bookmarks)
//! and the way into them: signing in with Bungie.

mod loadouts;
mod my_outfits;
mod saved;
pub(crate) mod sign_in;

pub use self::{
    loadouts::LoadoutsPage,
    my_outfits::{DeleteOutfit, MyOutfitsPage},
    saved::{SaveOutfit, SavedPage},
};
