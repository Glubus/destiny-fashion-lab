mod common;

use common::database;
use entities::{accounts, outfits as rows, saved_outfits as saved};
use queries::{outfits, saved_outfits};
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

async fn outfit(db: &DatabaseConnection, code: &str, owner: i64) -> i64 {
    outfits::insert(
        db,
        &outfits::NewOutfit {
            code,
            name: code,
            payload: &json!({}),
            owner_id: owner,
            listed: false,
            class: "titan",
            body: "a",
            image_key: None,
        },
    )
    .await
    .unwrap()
    .unwrap()
    .id
}

async fn rows_of(db: &DatabaseConnection) -> usize {
    saved::Entity::find().all(db).await.unwrap().len()
}

#[tokio::test]
async fn saving_twice_keeps_one_row() {
    let db = database().await;
    let a = account(&db, "a").await;
    let o = outfit(&db, "x", a).await;
    saved_outfits::add(&db, a, o).await.unwrap();
    saved_outfits::add(&db, a, o).await.unwrap();
    assert_eq!(rows_of(&db).await, 1);
}

#[tokio::test]
async fn remove_takes_off_one_account_only_and_tolerates_unsaved() {
    let db = database().await;
    let a = account(&db, "a").await;
    let b = account(&db, "b").await;
    let o = outfit(&db, "x", a).await;
    saved_outfits::add(&db, a, o).await.unwrap();
    saved_outfits::add(&db, b, o).await.unwrap();
    saved_outfits::remove(&db, a, o).await.unwrap();
    saved_outfits::remove(&db, a, o).await.unwrap();
    let left = saved::Entity::find().all(&db).await.unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].account_id, b);
}

#[tokio::test]
async fn the_list_and_the_codes_are_the_accounts_saves_last_saved_first() {
    let db = database().await;
    let a = account(&db, "a").await;
    let b = account(&db, "b").await;
    let one = outfit(&db, "one", a).await;
    let two = outfit(&db, "two", a).await;
    let three = outfit(&db, "three", a).await;
    saved_outfits::add(&db, b, two).await.unwrap();
    saved_outfits::add(&db, b, one).await.unwrap();
    saved_outfits::add(&db, a, three).await.unwrap();

    assert_eq!(saved_outfits::codes(&db, b).await.unwrap(), ["one", "two"]);
    let page = saved_outfits::list(&db, b, 1, 1).await.unwrap();
    assert_eq!((page.total_items, page.total_pages), (2, 2));
    let codes: Vec<_> = page
        .items
        .into_iter()
        .map(|o: rows::Model| o.code)
        .collect();
    assert_eq!(codes, ["one"]);
    let page = saved_outfits::list(&db, b, 2, 1).await.unwrap();
    assert_eq!(page.items[0].code, "two");
    assert!(saved_outfits::codes(&db, b + 9).await.unwrap().is_empty());
}

#[tokio::test]
async fn counts_group_by_outfit_and_skip_unsaved_ones() {
    let db = database().await;
    let a = account(&db, "a").await;
    let b = account(&db, "b").await;
    let one = outfit(&db, "one", a).await;
    let two = outfit(&db, "two", a).await;
    let three = outfit(&db, "three", a).await;
    saved_outfits::add(&db, a, one).await.unwrap();
    saved_outfits::add(&db, b, one).await.unwrap();
    saved_outfits::add(&db, a, two).await.unwrap();
    let mut counts = saved_outfits::counts(&db, &[one, two, three])
        .await
        .unwrap();
    counts.sort_unstable();
    assert_eq!(counts, [(one, 2), (two, 1)]);
    assert!(saved_outfits::counts(&db, &[]).await.unwrap().is_empty());
}
