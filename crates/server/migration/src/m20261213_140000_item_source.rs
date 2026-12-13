use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// `source` says where an item comes from (the `sourceString` of its
/// collectible, e.g. "Eververse"); filled by the next manifest import.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.alter_table(
            Table::alter()
                .table(Alias::new("items"))
                .add_column(ColumnDef::new(Alias::new("source")).text())
                .to_owned(),
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.alter_table(
            Table::alter()
                .table(Alias::new("items"))
                .drop_column(Alias::new("source"))
                .to_owned(),
        )
        .await
    }
}
