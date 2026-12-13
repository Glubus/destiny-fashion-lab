// sea-orm writes `pub enum Relation {}` for tables with no relations, and
// `cargo loco db entities` rewrites these files, so the allow lives here.
#[allow(unknown_lints, clippy::empty_enums)]
pub mod _entities;
pub mod accounts;
pub mod animated_dyes;
pub mod apply_outfit;
pub mod cdn_files;
pub mod character_loadouts;
pub mod character_outfit;
pub mod items;
pub mod loadouts_overview;
pub mod manifest_definitions;
pub mod manifest_imports;
pub mod outfit_wear_counts;
pub mod outfits;
pub mod owned;
pub mod saved_outfits;
pub mod sessions;
