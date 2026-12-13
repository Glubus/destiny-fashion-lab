use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// `look_key` identifies what an item looks like (reissues share it) and
/// `collectible_hash` links it to the collectible that records whether an
/// account unlocked it. Both are filled by the next manifest import; rows
/// from before it have an empty key.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.alter_table(
            Table::alter()
                .table(Alias::new("items"))
                .add_column(
                    ColumnDef::new(Alias::new("look_key"))
                        .string()
                        .not_null()
                        .default(""),
                )
                .to_owned(),
        )
        .await?;
        m.alter_table(
            Table::alter()
                .table(Alias::new("items"))
                .add_column(ColumnDef::new(Alias::new("collectible_hash")).big_integer())
                .to_owned(),
        )
        .await?;
        m.create_index(
            Index::create()
                .name("idx_items_look_key")
                .table(Alias::new("items"))
                .col(Alias::new("look_key"))
                .to_owned(),
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.drop_index(
            Index::drop()
                .name("idx_items_look_key")
                .table(Alias::new("items"))
                .to_owned(),
        )
        .await?;
        m.alter_table(
            Table::alter()
                .table(Alias::new("items"))
                .drop_column(Alias::new("look_key"))
                .to_owned(),
        )
        .await?;
        m.alter_table(
            Table::alter()
                .table(Alias::new("items"))
                .drop_column(Alias::new("collectible_hash"))
                .to_owned(),
        )
        .await
    }
}
