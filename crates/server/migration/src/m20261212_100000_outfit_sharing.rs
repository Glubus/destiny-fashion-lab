use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// What sharing needs of an outfit: the gallery opt-in (`listed`), the
/// view counter, `class` and `body` copied out of the payload so the gallery
/// can filter on them, and the storage key of the preview image.
///
/// Outfits saved before this are unlisted, so their empty `class` and `body`
/// never show anywhere.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        // One column per statement: SQLite adds a single column at a time.
        let columns = [
            ColumnDef::new(Alias::new("listed"))
                .boolean()
                .not_null()
                .default(false)
                .to_owned(),
            ColumnDef::new(Alias::new("views"))
                .big_integer()
                .not_null()
                .default(0)
                .to_owned(),
            ColumnDef::new(Alias::new("class"))
                .string()
                .not_null()
                .default("")
                .to_owned(),
            ColumnDef::new(Alias::new("body"))
                .string()
                .not_null()
                .default("")
                .to_owned(),
            ColumnDef::new(Alias::new("image_key"))
                .string()
                .null()
                .to_owned(),
        ];
        for mut column in columns {
            m.alter_table(
                Table::alter()
                    .table(Alias::new("outfits"))
                    .add_column(&mut column)
                    .to_owned(),
            )
            .await?;
        }
        m.create_index(
            Index::create()
                .name("idx_outfits_listed_created_at")
                .table(Alias::new("outfits"))
                .col(Alias::new("listed"))
                .col(Alias::new("created_at"))
                .to_owned(),
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.drop_index(
            Index::drop()
                .name("idx_outfits_listed_created_at")
                .table(Alias::new("outfits"))
                .to_owned(),
        )
        .await?;
        for column in ["listed", "views", "class", "body", "image_key"] {
            m.alter_table(
                Table::alter()
                    .table(Alias::new("outfits"))
                    .drop_column(Alias::new(column))
                    .to_owned(),
            )
            .await?;
        }
        Ok(())
    }
}
