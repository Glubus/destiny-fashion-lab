mod common;

use common::database;
use queries::manifest_imports as imports;

#[tokio::test]
async fn latest_is_the_last_recorded() {
    let db = database().await;
    assert!(imports::latest(&db).await.unwrap().is_none());
    imports::record(&db, "v1", 1, 2, 3).await.unwrap();
    imports::record(&db, "v2", 4, 5, 6).await.unwrap();
    let latest = imports::latest(&db).await.unwrap().unwrap();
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
async fn recording_a_version_again_replaces_its_record() {
    let db = database().await;
    let first = imports::record(&db, "v1", 1, 1, 1).await.unwrap();
    let second = imports::record(&db, "v1", 9, 9, 9).await.unwrap();
    assert_ne!(first.id, second.id);
    let latest = imports::latest(&db).await.unwrap().unwrap();
    assert_eq!((latest.id, latest.armor), (second.id, 9));
    use entities::manifest_imports::Entity;
    use sea_orm::EntityTrait as _;
    assert_eq!(Entity::find().all(&db).await.unwrap().len(), 1);
}
