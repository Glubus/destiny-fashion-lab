//! The catalog of the site: gear items read from the Bungie manifest,
//! the loadout and weapon definitions beside them, and the import that
//! replaces them.

mod error;
pub mod items;
pub mod manifest;

pub use error::Error;
pub use manifest::{definitions as manifest_definitions, import, imports as manifest_imports};
