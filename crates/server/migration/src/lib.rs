#![allow(elided_lifetimes_in_paths)]
#![allow(clippy::wildcard_imports)]
pub use sea_orm_migration::prelude::*;

mod m20261211_170000_items;
mod m20261211_170001_manifest_imports;
mod m20261211_170002_outfits;
mod m20261211_190000_add_dye_slots_to_items;
mod m20261212_100000_outfit_sharing;
mod m20261212_110000_accounts;
mod m20261212_110001_sessions;
mod m20261212_130000_manifest_definitions;
mod m20261213_100000_saved_outfits;
mod m20261213_120000_item_look_and_collectible;
mod m20261213_140000_item_source;
mod m20261213_160000_outfit_wears;
mod m20261213_170000_outfit_wear_counts;
mod m20261213_170100_seal_sessions;
mod m20261214_120000_query_indexes;
mod m20261214_150000_item_color;
mod m20261217_100000_outfit_social;
mod m20261218_100000_item_game;
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20261211_170000_items::Migration),
            Box::new(m20261211_170001_manifest_imports::Migration),
            Box::new(m20261211_170002_outfits::Migration),
            Box::new(m20261211_190000_add_dye_slots_to_items::Migration),
            Box::new(m20261212_100000_outfit_sharing::Migration),
            Box::new(m20261212_110000_accounts::Migration),
            Box::new(m20261212_110001_sessions::Migration),
            Box::new(m20261212_130000_manifest_definitions::Migration),
            Box::new(m20261213_100000_saved_outfits::Migration),
            Box::new(m20261213_120000_item_look_and_collectible::Migration),
            Box::new(m20261213_140000_item_source::Migration),
            Box::new(m20261213_160000_outfit_wears::Migration),
            Box::new(m20261213_170100_seal_sessions::Migration),
            Box::new(m20261213_170000_outfit_wear_counts::Migration),
            Box::new(m20261214_120000_query_indexes::Migration),
            Box::new(m20261214_150000_item_color::Migration),
            Box::new(m20261217_100000_outfit_social::Migration),
            Box::new(m20261218_100000_item_game::Migration),
            // inject-above (do not remove this comment)
        ]
    }
}
