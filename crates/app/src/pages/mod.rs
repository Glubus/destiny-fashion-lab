//! The routes of the site and what is drawn on them.

mod chrome;
mod creator;
mod editor;
mod gallery;
mod landing;
mod loadouts;
mod look;
mod my_outfits;
mod saved;
mod shared;
mod stage;
mod thumbnails;
#[cfg(any(feature = "hydrate", test))]
mod touch;

pub use self::{
    chrome::{CharacterBanner, ImportToast, NavBar},
    creator::Creator,
    editor::EditorPage,
    gallery::Gallery,
    landing::Landing,
    loadouts::LoadoutsPage,
    my_outfits::MyOutfitsPage,
    saved::SavedPage,
    shared::{Look, NotFound, Shared},
};

pub const SITE_NAME: &str = "Destiny Fashion Lab";
