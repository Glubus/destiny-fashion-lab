use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// Bungie.net accounts that signed in. `destiny_membership_*` is the
/// primary (cross-save) Destiny 2 membership, refreshed at every sign-in;
/// both are null for an account that never played Destiny 2.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "accounts",
            &[
                ("id", ColType::PkAuto),
                ("bungie_id", ColType::StringUniq),
                ("display_name", ColType::String),
                ("destiny_membership_type", ColType::IntegerNull),
                ("destiny_membership_id", ColType::StringNull),
            ],
            &[],
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "accounts").await
    }
}
