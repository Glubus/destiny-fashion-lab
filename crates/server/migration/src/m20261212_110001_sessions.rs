use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// Browser sessions. `token_hash` is the SHA-256 of the cookie's random
/// token; the Bungie tokens stay on the server.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "sessions",
            &[
                ("id", ColType::PkAuto),
                ("token_hash", ColType::StringUniq),
                ("access_token", ColType::Text),
                ("access_expires_at", ColType::TimestampWithTimeZone),
                ("refresh_token", ColType::Text),
                ("refresh_expires_at", ColType::TimestampWithTimeZone),
            ],
            &[("accounts", "")],
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "sessions").await
    }
}
