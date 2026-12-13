use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// The outfits an account saved from the gallery to put them on later: one
/// row per account and outfit, newest `created_at` first when listed.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "saved_outfits",
            &[("id", ColType::PkAuto)],
            &[("accounts", ""), ("outfits", "")],
        )
        .await?;
        // An account saves an outfit once; the list reads it by account, newest first.
        m.create_index(
            Index::create()
                .name("idx_saved_outfits_account_outfit")
                .table(Alias::new("saved_outfits"))
                .col(Alias::new("account_id"))
                .col(Alias::new("outfit_id"))
                .unique()
                .to_owned(),
        )
        .await?;
        m.create_index(
            Index::create()
                .name("idx_saved_outfits_account_created_at")
                .table(Alias::new("saved_outfits"))
                .col(Alias::new("account_id"))
                .col(Alias::new("created_at"))
                .to_owned(),
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "saved_outfits").await
    }
}
