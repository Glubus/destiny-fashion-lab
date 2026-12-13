use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// `wears` counts the runs of "Wear in game" started from a shared outfit
/// that Bungie let through.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.alter_table(
            Table::alter()
                .table(Alias::new("outfits"))
                .add_column(
                    ColumnDef::new(Alias::new("wears"))
                        .big_integer()
                        .not_null()
                        .default(0),
                )
                .to_owned(),
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.alter_table(
            Table::alter()
                .table(Alias::new("outfits"))
                .drop_column(Alias::new("wears"))
                .to_owned(),
        )
        .await
    }
}
