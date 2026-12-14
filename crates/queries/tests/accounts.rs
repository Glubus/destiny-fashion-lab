mod common;

use queries::accounts;
use sea_orm::prelude::DateTimeWithTimeZone;

fn at(s: &str) -> DateTimeWithTimeZone {
    s.parse().expect("timestamp")
}

#[tokio::test]
async fn upsert_creates_then_refreshes_the_same_row() {
    let db = common::database().await;
    let first = accounts::upsert(
        &db,
        "b1",
        "Old",
        Some(3),
        Some("m1"),
        at("2024-01-01T00:00:00Z"),
    )
    .await
    .unwrap();
    let again = accounts::upsert(&db, "b1", "New", None, None, at("2024-02-01T00:00:00Z"))
        .await
        .unwrap();
    assert_eq!(first.id, again.id);
    assert_eq!(again.display_name, "New");
    assert_eq!(again.destiny_membership_type, None);
    assert_eq!(again.destiny_membership_id, None);
    assert_eq!(again.updated_at, at("2024-02-01T00:00:00Z"));
    let other = accounts::upsert(&db, "b2", "X", None, None, at("2024-02-01T00:00:00Z"))
        .await
        .unwrap();
    assert_ne!(other.id, first.id);
}

#[tokio::test]
async fn find_returns_the_row_or_none() {
    let db = common::database().await;
    let made = accounts::upsert(
        &db,
        "b1",
        "A",
        Some(1),
        Some("m"),
        at("2024-01-01T00:00:00Z"),
    )
    .await
    .unwrap();
    assert_eq!(
        accounts::find(&db, made.id).await.unwrap(),
        Some(made.clone())
    );
    assert_eq!(accounts::find(&db, made.id + 1).await.unwrap(), None);
}

#[tokio::test]
async fn authors_are_the_known_accounts_only() {
    let db = common::database().await;
    let now = at("2024-01-01T00:00:00Z");
    let a = accounts::upsert(&db, "a#1", "alice", None, None, now)
        .await
        .unwrap()
        .id;
    let b = accounts::upsert(&db, "b#1", "bob", None, None, now)
        .await
        .unwrap()
        .id;
    let mut found = accounts::authors(&db, &[a, b, b + 50]).await.unwrap();
    found.sort();
    assert_eq!(found, [(a, "alice".to_owned()), (b, "bob".to_owned())]);
    assert!(accounts::authors(&db, &[]).await.unwrap().is_empty());
}
