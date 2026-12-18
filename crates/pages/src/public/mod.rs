//! The pages anyone can open: the landing page, the gallery with the
//! creators' lists, one shared outfit, and what's new.

mod changelog;
mod creator;
pub(crate) mod gallery;
mod landing;
mod shared;

pub use self::{
    changelog::{ChangelogNotice, ChangelogPage, RELEASES},
    creator::Creator,
    gallery::Gallery,
    landing::Landing,
    shared::{Look, NotFound, Shared},
};
