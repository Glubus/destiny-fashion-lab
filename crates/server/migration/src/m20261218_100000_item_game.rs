use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// The columns `items` keeps across the rebuild, in table order.
const COLUMNS: &str = "created_at, updated_at, id, hash, kind, class, slot, name, icon, season, \
     exotic, asset, dye_slots, look_key, collectible_hash, source, colors, palette";

/// `items` and the import records gain the `game` of their manifest
/// (`destiny2` or `destiny1`); every row so far is Destiny 2. Bungie reuses
/// hashes across the games, so an item is unique by game and hash, not by
/// hash alone. `SQLite` cannot drop the column's own `UNIQUE`: the table is
/// rebuilt, with its rows and ids.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        rebuild_items(
            m,
            r#""game" varchar NOT NULL DEFAULT 'destiny2',
               UNIQUE ("game", "hash")"#,
            "",
        )
        .await?;
        let db = m.get_connection();
        db.execute_unprepared(
            r#"CREATE INDEX "idx_items_game_kind_class_slot"
               ON "items" ("game", "kind", "class", "slot")"#,
        )
        .await?;
        m.alter_table(
            Table::alter()
                .table(Alias::new("manifest_imports"))
                .add_column(
                    ColumnDef::new(Alias::new("game"))
                        .string()
                        .not_null()
                        .default("destiny2"),
                )
                .to_owned(),
        )
        .await
    }

    /// Drops the Destiny 1 rows: a hash alone is unique again.
    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.alter_table(
            Table::alter()
                .table(Alias::new("manifest_imports"))
                .drop_column(Alias::new("game"))
                .to_owned(),
        )
        .await?;
        rebuild_items(m, "", r#"WHERE "game" = 'destiny2'"#).await?;
        m.get_connection()
            .execute_unprepared(
                r#"CREATE INDEX "idx_items_kind_class_slot"
                   ON "items" ("kind", "class", "slot")"#,
            )
            .await?;
        Ok(())
    }
}

/// Rebuilds `items` with the columns of the first migrations plus `extra`
/// (column and table constraints, after a comma when not empty; `hash` is
/// unique on its own without it), copying the [`COLUMNS`] of the rows
/// `filter` keeps. Indexes go with the old table; `idx_items_look_key` is
/// made again.
async fn rebuild_items(m: &SchemaManager<'_>, extra: &str, filter: &str) -> Result<(), DbErr> {
    let (hash, extra) = if extra.is_empty() {
        (r#""hash" integer NOT NULL UNIQUE"#, String::new())
    } else {
        (r#""hash" integer NOT NULL"#, format!(",\n{extra}"))
    };
    let db = m.get_connection();
    db.execute_unprepared(&format!(
        r#"CREATE TABLE "items_rebuilt" (
            "created_at" timestamp_with_timezone_text NOT NULL DEFAULT CURRENT_TIMESTAMP,
            "updated_at" timestamp_with_timezone_text NOT NULL DEFAULT CURRENT_TIMESTAMP,
            "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
            {hash},
            "kind" varchar NOT NULL,
            "class" varchar NULL,
            "slot" varchar NULL,
            "name" varchar NOT NULL,
            "icon" varchar NULL,
            "season" integer NULL,
            "exotic" boolean NOT NULL,
            "asset" json_text NOT NULL,
            "dye_slots" json_text NOT NULL DEFAULT '{{}}',
            "look_key" varchar NOT NULL DEFAULT '',
            "collectible_hash" integer,
            "source" text,
            "colors" text,
            "palette" text{extra}
        )"#
    ))
    .await?;
    db.execute_unprepared(&format!(
        r#"INSERT INTO "items_rebuilt" ({COLUMNS}) SELECT {COLUMNS} FROM "items" {filter}"#
    ))
    .await?;
    db.execute_unprepared(r#"DROP TABLE "items""#).await?;
    db.execute_unprepared(r#"ALTER TABLE "items_rebuilt" RENAME TO "items""#)
        .await?;
    db.execute_unprepared(r#"CREATE INDEX "idx_items_look_key" ON "items" ("look_key")"#)
        .await?;
    Ok(())
}
