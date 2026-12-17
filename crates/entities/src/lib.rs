//! `SeaORM` entities, one module per table. The modules but `behavior` are
//! written by `sea-orm-codegen`; `behavior` holds the trait impls the
//! generated types need, which cannot live in the crates that use them.

// sea-orm writes `pub enum Relation {}` for tables with no relations, so the
// allow lives here.
#![allow(unknown_lints, clippy::empty_enums)]

pub mod prelude;

pub mod accounts;
pub mod items;
pub mod manifest_definitions;
pub mod manifest_imports;
pub mod outfit_comments;
pub mod outfit_likes;
pub mod outfit_tags;
pub mod outfit_wear_counts;
pub mod outfits;
pub mod saved_outfits;
pub mod sessions;

mod behavior;
