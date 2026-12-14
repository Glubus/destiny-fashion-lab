//! The routes of the site and what is drawn on them.

mod changelog;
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
    changelog::{ChangelogNotice, ChangelogPage, RELEASES},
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

/// The pages' own sheets, to follow the components' in the site's stylesheet;
/// a later rule wins a tie.
pub const SHEETS: [&str; 2] = [
    include_str!("../style/pages.css"),
    include_str!("../style/stage.css"),
];
