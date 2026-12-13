use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// Which accounts wore which shared outfit in game: one row per account and
/// outfit, so a run counts as a wear of the outfit once per account.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "outfit_wear_counts",
            &[("id", ColType::PkAuto)],
            &[("accounts", ""), ("outfits", "")],
        )
        .await?;
        m.create_index(
            Index::create()
                .name("idx_outfit_wear_counts_account_outfit")
                .table(Alias::new("outfit_wear_counts"))
                .col(Alias::new("account_id"))
                .col(Alias::new("outfit_id"))
                .unique()
                .to_owned(),
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "outfit_wear_counts").await
    }
}
