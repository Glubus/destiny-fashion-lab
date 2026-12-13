use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// The Bungie tokens of the sessions are now encrypted at rest. The rows
/// that exist hold them in plaintext and cannot be read back as sealed
/// values: they are deleted, and their users sign in again.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.exec_stmt(
            Query::delete()
                .from_table(Alias::new("sessions"))
                .to_owned(),
        )
        .await
    }

    /// Sessions deleted by `up` are gone for good.
    async fn down(&self, _m: &SchemaManager) -> Result<(), DbErr> {
        Ok(())
    }
}
