use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// Small manifest definitions the catalog does not hold, one row per
/// `(kind, hash)`: the name, color image and icon image of in-game
/// loadouts, and the bucket of each weapon. Filled by `import_manifest`.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "manifest_definitions",
            &[
                ("id", ColType::PkAuto),
                ("kind", ColType::String),
                ("hash", ColType::BigInteger),
                ("value", ColType::String),
            ],
            &[],
        )
        .await?;
        m.create_index(
            Index::create()
                .name("idx_manifest_definitions_kind_hash")
                .table(Alias::new("manifest_definitions"))
                .col(Alias::new("kind"))
                .col(Alias::new("hash"))
                .unique()
                .to_owned(),
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "manifest_definitions").await
    }
}
