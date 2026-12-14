mod common;

use common::database;
use entities::manifest_definitions::ActiveModel;
use queries::manifest_definitions as definitions;
use sea_orm::ActiveValue::Set;

fn row(kind: &str, hash: i64, value: &str) -> ActiveModel {
    ActiveModel {
        kind: Set(kind.to_owned()),
        hash: Set(hash),
        value: Set(value.to_owned()),
        ..Default::default()
    }
}

#[tokio::test]
async fn replace_all_swaps_the_whole_table() {
    let db = database().await;
    assert!(definitions::is_empty(&db).await.unwrap());
    definitions::replace_all(&db, vec![row("loadout_name", 1, "Old")])
        .await
        .unwrap();
    assert!(!definitions::is_empty(&db).await.unwrap());

    definitions::replace_all(&db, vec![row("weapon_bucket", 2, "10")])
        .await
        .unwrap();
    assert!(
        definitions::values(&db, "loadout_name", &[1])
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        definitions::values(&db, "weapon_bucket", &[2])
            .await
            .unwrap()[&2],
        "10"
    );
}

#[tokio::test]
async fn replace_all_inserts_more_rows_than_one_batch() {
    let db = database().await;
    let rows = (0..2500).map(|n| row("weapon_bucket", n, "1")).collect();
    definitions::replace_all(&db, rows).await.unwrap();
    let hashes: Vec<u32> = (0..2500).collect();
    // Probe a slice: the bound-variable limit applies to this read too.
    let found = definitions::values(&db, "weapon_bucket", &hashes[..500])
        .await
        .unwrap();
    assert_eq!(found.len(), 500);
}

#[tokio::test]
async fn values_filter_by_kind_and_hash() {
    let db = database().await;
    definitions::replace_all(
        &db,
        vec![
            row("loadout_name", 1, "Raid"),
            row("weapon_bucket", 1, "7"),
            row("loadout_name", 2, "PvP"),
        ],
    )
    .await
    .unwrap();
    let found = definitions::values(&db, "loadout_name", &[1, 3])
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[&1], "Raid");
}

#[tokio::test]
async fn gear_assets_reads_id_and_json() {
    use sea_orm::{ConnectionTrait as _, Database};
    let gear = Database::connect("sqlite::memory:").await.unwrap();
    gear.execute_unprepared(
        "CREATE TABLE DestinyGearAssetsDefinition (id INTEGER PRIMARY KEY, json TEXT);
         INSERT INTO DestinyGearAssetsDefinition VALUES (-5, '{\"a\":1}'), (7, '{}');",
    )
    .await
    .unwrap();
    let mut rows = definitions::gear_assets(&gear).await.unwrap();
    rows.sort();
    assert_eq!(
        rows,
        vec![(-5, "{\"a\":1}".to_owned()), (7, "{}".to_owned())]
    );
}
