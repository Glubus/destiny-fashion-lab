//! The outfits shared on the site: their stored format, the rules they
//! follow, and what the outfits table can do.

mod checks;
mod model;
pub(crate) mod queries;

pub use checks::Problems;
pub use entities::outfits::{ActiveModel, Column, Entity, Model};
pub use model::{
    Filter, IMAGE_MAX_BYTES, IMAGE_SIZE, NewOutfit, Payload, Piece, PoseAngles, PreviewImage, Sort,
    V1, WeaponPiece, clean_name,
};
pub use queries::{Details, MAX_PAGE, ModelExt, ViewLedger};

pub type Outfits = Entity;
