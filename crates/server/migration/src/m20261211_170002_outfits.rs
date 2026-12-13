use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "outfits",
            &[
                ("id", ColType::PkAuto),
                ("code", ColType::StringUniq),
                ("name", ColType::String),
                ("payload", ColType::Json),
                ("owner_id", ColType::BigIntegerNull),
            ],
            &[],
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "outfits").await
    }
}
