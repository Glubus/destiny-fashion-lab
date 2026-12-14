//! What every page has around it: the navigation bar with the account's end of
//! it, and the toast of an import.

mod account;
mod navbar;

pub use self::{
    account::{CharacterBanner, ImportToast},
    navbar::NavBar,
};
