use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// Investment hash of each dye in the item's translation block → armor dye
/// channel (0 plate, 1 cloth, 2 suit). Filled by the next import.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.alter_table(
            Table::alter()
                .table(Alias::new("items"))
                .add_column(
                    ColumnDef::new(Alias::new("dye_slots"))
                        .json()
                        .not_null()
                        .default("{}"),
                )
                .to_owned(),
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.alter_table(
            Table::alter()
                .table(Alias::new("items"))
                .drop_column(Alias::new("dye_slots"))
                .to_owned(),
        )
        .await
    }
}
