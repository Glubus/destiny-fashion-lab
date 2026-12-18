//! The outfits shared on the site: their stored format, the rules they
//! follow, and what the outfits table can do.

mod check;
mod filter;
mod model_ext;
mod new_outfit;
pub(crate) mod page;
mod payload;
mod preview_image;
mod view_ledger;

pub use check::Problems;
pub use entities::outfits::{ActiveModel, Column, Entity, Model};
pub use filter::{Filter, Sort};
pub use model_ext::{Details, ModelExt};
pub use new_outfit::{NewOutfit, clean_name};
pub use page::MAX_PAGE;
pub use payload::{Payload, Piece, PoseAngles, V1, WeaponPiece};
pub use preview_image::{IMAGE_MAX_BYTES, IMAGE_SIZE, PreviewImage};
pub use view_ledger::ViewLedger;

pub type Outfits = Entity;
