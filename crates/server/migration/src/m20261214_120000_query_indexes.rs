use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// `(name, table, columns)` of the indexes the queries of the `queries`
/// crate read through and no earlier index serves.
const INDEXES: [(&str, &str, &[&str]); 4] = [
    // An account's own outfits, newest first (`outfits::owned_by`,
    // `codes_owned`, `count_owned`, the gallery's author filter).
    (
        "idx_outfits_owner_created_at",
        "outfits",
        &["owner_id", "created_at"],
    ),
    // The gallery sorted by popularity (`idx_outfits_listed_created_at`
    // serves the newest-first sort only).
    (
        "idx_outfits_listed_views_created_at",
        "outfits",
        &["listed", "views", "created_at"],
    ),
    // The saves of an outfit (`saved_outfits::counts`,
    // `delete_of_outfit`): the unique index starts with `account_id`.
    ("idx_saved_outfits_outfit", "saved_outfits", &["outfit_id"]),
    // The sweep of expired sessions (`sessions::delete_expired`).
    (
        "idx_sessions_refresh_expires_at",
        "sessions",
        &["refresh_expires_at"],
    ),
];

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        for (name, table, columns) in INDEXES {
            let mut index = Index::create();
            index.name(name).table(Alias::new(table));
            for column in columns {
                index.col(Alias::new(*column));
            }
            m.create_index(index.to_owned()).await?;
        }
        Ok(())
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        for (name, table, _) in INDEXES {
            m.drop_index(Index::drop().name(name).table(Alias::new(table)).to_owned())
                .await?;
        }
        Ok(())
    }
}
