use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "items",
            &[
                ("id", ColType::PkAuto),
                ("hash", ColType::BigIntegerUniq),
                ("kind", ColType::String),
                ("class", ColType::StringNull),
                ("slot", ColType::StringNull),
                ("name", ColType::String),
                ("icon", ColType::StringNull),
                ("season", ColType::BigIntegerNull),
                ("exotic", ColType::Boolean),
                ("asset", ColType::Json),
            ],
            &[],
        )
        .await?;
        // The catalog is always filtered by kind, then class and slot.
        m.create_index(
            Index::create()
                .name("idx_items_kind_class_slot")
                .table(Alias::new("items"))
                .col(Alias::new("kind"))
                .col(Alias::new("class"))
                .col(Alias::new("slot"))
                .to_owned(),
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "items").await
    }
}
