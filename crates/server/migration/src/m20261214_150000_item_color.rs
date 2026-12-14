use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// `colors` is a shader's color families (a JSON array of names: `["red",
/// "black"]`) and `palette` the tints of its dyes (JSON). Neither can be
/// read here (they come from files of Bungie's CDN): both stay `NULL` until
/// `import_manifest` or `fill_shader_palettes` runs.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        for column in ["colors", "palette"] {
            m.alter_table(
                Table::alter()
                    .table(Alias::new("items"))
                    .add_column(ColumnDef::new(Alias::new(column)).text())
                    .to_owned(),
            )
            .await?;
        }
        Ok(())
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        for column in ["palette", "colors"] {
            m.alter_table(
                Table::alter()
                    .table(Alias::new("items"))
                    .drop_column(Alias::new(column))
                    .to_owned(),
            )
            .await?;
        }
        Ok(())
    }
}
