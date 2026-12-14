//! A migrated in-memory database and rows to put in it.

use entities::items;
use migration::{Migrator, MigratorTrait as _};
use sea_orm::{ActiveValue::Set, ConnectOptions, Database, DatabaseConnection};
use serde_json::json;

/// An empty database with every migration applied. One connection only: each
/// connection of `sqlite::memory:` would be a database of its own.
pub async fn database() -> DatabaseConnection {
    let mut options = ConnectOptions::new("sqlite::memory:");
    options.max_connections(1).sqlx_logging(false);
    let db = Database::connect(options).await.expect("connect");
    Migrator::up(&db, None).await.expect("migrate");
    db
}

/// A catalog row to insert; everything not named is plain.
#[allow(
    dead_code,
    reason = "each test binary compiles this module; only some insert items"
)]
pub fn item(hash: i64, name: &str) -> items::ActiveModel {
    items::ActiveModel {
        hash: Set(hash),
        kind: Set("armor".to_owned()),
        class: Set(Some("titan".to_owned())),
        slot: Set(Some("helmet".to_owned())),
        name: Set(name.to_owned()),
        icon: Set(None),
        season: Set(None),
        exotic: Set(false),
        look_key: Set(String::new()),
        collectible_hash: Set(None),
        source: Set(None),
        asset: Set(json!({})),
        dye_slots: Set(json!({})),
        ..Default::default()
    }
}
