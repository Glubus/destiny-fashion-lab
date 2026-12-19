mod common;

use common::database;
use queries::manifest_imports as imports;

#[tokio::test]
async fn latest_is_the_last_recorded() {
    let db = database().await;
    assert!(imports::latest(&db, "destiny2").await.unwrap().is_none());
    imports::record(&db, "destiny2", "v1", 1, 2, 3)
        .await
        .unwrap();
    imports::record(&db, "destiny2", "v2", 4, 5, 6)
        .await
        .unwrap();
    let latest = imports::latest(&db, "destiny2").await.unwrap().unwrap();
    assert_eq!(
        (
            latest.version.as_str(),
            latest.armor,
            latest.ornaments,
            latest.shaders
        ),
        ("v2", 4, 5, 6)
    );
}

#[tokio::test]
async fn each_game_has_its_own_latest_import() {
    let db = database().await;
    imports::record(&db, "destiny2", "d2", 1, 2, 3)
        .await
        .unwrap();
    imports::record(&db, "destiny1", "d1", 4, 0, 5)
        .await
        .unwrap();
    let version = |game| {
        let db = &db;
        async move { imports::latest(db, game).await.unwrap().unwrap().version }
    };
    assert_eq!(version("destiny2").await, "d2");
    assert_eq!(version("destiny1").await, "d1");
}

#[tokio::test]
async fn recording_a_version_again_replaces_its_record() {
    let db = database().await;
    let first = imports::record(&db, "destiny2", "v1", 1, 1, 1)
        .await
        .unwrap();
    let second = imports::record(&db, "destiny2", "v1", 9, 9, 9)
        .await
        .unwrap();
    assert_ne!(first.id, second.id);
    let latest = imports::latest(&db, "destiny2").await.unwrap().unwrap();
    assert_eq!((latest.id, latest.armor), (second.id, 9));
    use entities::manifest_imports::Entity;
    use sea_orm::EntityTrait as _;
    assert_eq!(Entity::find().all(&db).await.unwrap().len(), 1);
}
