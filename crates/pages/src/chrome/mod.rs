//! What every page has around it: the navigation bar with the account's end of
//! it, and the toast of an import.

mod accent;
mod account;
pub(crate) mod look;
mod navbar;

pub use self::{
    accent::{APPLY_SAVED, AccentPicker},
    account::{CharacterBanner, ImportToast},
    navbar::NavBar,
};
