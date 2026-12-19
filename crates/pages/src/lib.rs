//! The routes of the site and what is drawn on them.

mod account;
mod chrome;
mod editor;
mod public;
mod social;
mod stage;
mod thumbnails;

pub use self::{
    account::{LoadoutsPage, MyOutfitsPage, SavedPage},
    chrome::{APPLY_SAVED, AccentPicker, CharacterBanner, ImportToast, NavBar},
    editor::EditorPage,
    public::{
        ChangelogNotice, ChangelogPage, Creator, Gallery, Landing, Look, NotFound, RELEASES, Shared,
    },
};

pub const SITE_NAME: &str = "Destiny Fashion Lab";

/// `path` as a value of a query parameter: everything but unreserved
/// characters and `/` in percent form.
pub(crate) fn percent_encoded(path: &str) -> String {
    use std::fmt::Write as _;

    path.bytes().fold(String::new(), |mut out, byte| {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
        out
    })
}

/// The pages' own sheets, to follow the components' in the site's stylesheet;
/// a later rule wins a tie.
pub const SHEETS: [&str; 2] = [
    include_str!("../style/pages.css"),
    include_str!("../style/stage.css"),
];
