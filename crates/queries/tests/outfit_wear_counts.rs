mod common;

use common::database;
use entities::{accounts, outfit_wear_counts as wears};
use queries::{outfit_wear_counts, outfits};
use sea_orm::{ActiveModelTrait as _, ActiveValue::Set, DatabaseConnection, EntityTrait as _};
use serde_json::json;

async fn account(db: &DatabaseConnection, name: &str) -> i64 {
    accounts::ActiveModel {
        bungie_id: Set(format!("{name}#0001")),
        display_name: Set(name.to_owned()),
        ..Default::default()
    }
    .insert(db)
    .await
    .expect("account")
    .id
}

async fn outfit(db: &DatabaseConnection, code: &str, owner: i64) {
    outfits::insert(
        db,
        &outfits::NewOutfit {
            code,
            name: code,
            payload: &json!({}),
            owner_id: owner,
            listed: true,
            class: "titan",
            body: "a",
            image_key: None,
        },
    )
    .await
    .unwrap()
    .unwrap();
}

async fn wears_of(db: &DatabaseConnection, code: &str) -> i64 {
    outfits::find_by_code(db, code)
        .await
        .unwrap()
        .unwrap()
        .wears
}

#[tokio::test]
async fn an_account_counts_once_per_outfit() {
    let db = database().await;
    let a = account(&db, "a").await;
    let b = account(&db, "b").await;
    outfit(&db, "x", a).await;
    outfit(&db, "y", a).await;

    assert!(outfit_wear_counts::record(&db, a, "x").await.unwrap());
    assert!(!outfit_wear_counts::record(&db, a, "x").await.unwrap());
    assert!(outfit_wear_counts::record(&db, b, "x").await.unwrap());
    assert!(outfit_wear_counts::record(&db, a, "y").await.unwrap());

    assert_eq!(wears_of(&db, "x").await, 2);
    assert_eq!(wears_of(&db, "y").await, 1);
    assert_eq!(wears::Entity::find().all(&db).await.unwrap().len(), 3);
}

#[tokio::test]
async fn an_unknown_code_counts_nothing() {
    let db = database().await;
    let a = account(&db, "a").await;
    assert!(!outfit_wear_counts::record(&db, a, "nope").await.unwrap());
    assert!(wears::Entity::find().all(&db).await.unwrap().is_empty());
}
