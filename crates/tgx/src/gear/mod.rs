//! Which files and geometries make up an item, for a body type. Port of
//! `TGXMLoader.filterFilesToLoad` and `TGXMLoader.selectArrangement` with
//! the default pattern of every region.

mod arrangement;
mod asset;
mod body;
mod coop;
mod gear_file;
mod region;

pub use self::{
    arrangement::{Arrangement, ArtContentSet, GearSet, Pattern, Region},
    asset::{Content, Files, GearAsset, IndexSet},
    body::Body,
    coop::{CoopTable, HOOD_TOP, PartKey, removes_hood},
    gear_file::Gear,
};
