use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// The social side of a shared outfit: who likes it, what people said under
/// it, and the tags its creator gave it. A row goes with its account (the
/// likes and comments) and with its outfit, whichever door deleted it.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "outfit_likes",
            &[("id", ColType::PkAuto)],
            &[("accounts", ""), ("outfits", "")],
        )
        .await?;
        // An account likes an outfit once.
        m.create_index(
            Index::create()
                .name("idx_outfit_likes_account_outfit")
                .table(Alias::new("outfit_likes"))
                .col(Alias::new("account_id"))
                .col(Alias::new("outfit_id"))
                .unique()
                .to_owned(),
        )
        .await?;
        // An outfit's likes, and its deletion (`delete_of_outfit`).
        m.create_index(
            Index::create()
                .name("idx_outfit_likes_outfit")
                .table(Alias::new("outfit_likes"))
                .col(Alias::new("outfit_id"))
                .to_owned(),
        )
        .await?;

        create_table(
            m,
            "outfit_comments",
            &[("id", ColType::PkAuto), ("body", ColType::Text)],
            &[("accounts", ""), ("outfits", "")],
        )
        .await?;
        // The comments of an outfit, newest first (`newest`, `count`), and
        // its deletion (`delete_of_outfit`).
        m.create_index(
            Index::create()
                .name("idx_outfit_comments_outfit_created_at")
                .table(Alias::new("outfit_comments"))
                .col(Alias::new("outfit_id"))
                .col(Alias::new("created_at"))
                .to_owned(),
        )
        .await?;

        create_table(
            m,
            "outfit_tags",
            &[
                ("id", ColType::PkAuto),
                ("tag", ColType::String),
                ("position", ColType::Integer),
            ],
            &[("outfits", "")],
        )
        .await?;
        // A tag sits on an outfit once...
        m.create_index(
            Index::create()
                .name("idx_outfit_tags_outfit_tag")
                .table(Alias::new("outfit_tags"))
                .col(Alias::new("outfit_id"))
                .col(Alias::new("tag"))
                .unique()
                .to_owned(),
        )
        .await?;
        // ...and the gallery reads the outfits of one tag.
        m.create_index(
            Index::create()
                .name("idx_outfit_tags_tag")
                .table(Alias::new("outfit_tags"))
                .col(Alias::new("tag"))
                .to_owned(),
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "outfit_tags").await?;
        drop_table(m, "outfit_comments").await?;
        drop_table(m, "outfit_likes").await
    }
}
