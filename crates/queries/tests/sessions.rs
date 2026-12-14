mod common;

use queries::{accounts, sessions};
use sea_orm::{DatabaseConnection, prelude::DateTimeWithTimeZone};

fn at(s: &str) -> DateTimeWithTimeZone {
    s.parse().expect("timestamp")
}

async fn account(db: &DatabaseConnection) -> i64 {
    accounts::upsert(db, "b1", "A", None, None, at("2024-01-01T00:00:00Z"))
        .await
        .unwrap()
        .id
}

fn new(hash: &str, account_id: i64, refresh_expires: &str) -> sessions::New {
    sessions::New {
        token_hash: hash.to_owned(),
        account_id,
        access_token: "a".to_owned(),
        access_expires_at: at("2024-01-01T01:00:00Z"),
        refresh_token: "r".to_owned(),
        refresh_expires_at: at(refresh_expires),
    }
}

#[tokio::test]
async fn insert_then_find_by_hash_and_id() {
    let db = common::database().await;
    let acc = account(&db).await;
    let s = sessions::insert(&db, new("h", acc, "2024-03-01T00:00:00Z"))
        .await
        .unwrap();
    assert_eq!(
        sessions::find_by_token_hash(&db, "h").await.unwrap(),
        Some(s.clone())
    );
    assert_eq!(sessions::find(&db, s.id).await.unwrap(), Some(s));
    assert_eq!(
        sessions::find_by_token_hash(&db, "nope").await.unwrap(),
        None
    );
    assert!(
        sessions::insert(&db, new("h", acc, "2024-03-01T00:00:00Z"))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn delete_expired_keeps_live_sessions() {
    let db = common::database().await;
    let acc = account(&db).await;
    sessions::insert(&db, new("old", acc, "2024-01-01T00:00:00Z"))
        .await
        .unwrap();
    sessions::insert(&db, new("live", acc, "2024-06-01T00:00:00Z"))
        .await
        .unwrap();
    let n = sessions::delete_expired(&db, at("2024-02-01T00:00:00Z"))
        .await
        .unwrap();
    assert_eq!(n, 1);
    assert!(
        sessions::find_by_token_hash(&db, "old")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        sessions::find_by_token_hash(&db, "live")
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn deletes_by_hash_and_by_id() {
    let db = common::database().await;
    let acc = account(&db).await;
    let a = sessions::insert(&db, new("a", acc, "2024-06-01T00:00:00Z"))
        .await
        .unwrap();
    sessions::insert(&db, new("b", acc, "2024-06-01T00:00:00Z"))
        .await
        .unwrap();
    sessions::delete_by_token_hash(&db, "b").await.unwrap();
    sessions::delete_by_token_hash(&db, "missing")
        .await
        .unwrap();
    assert!(
        sessions::find_by_token_hash(&db, "b")
            .await
            .unwrap()
            .is_none()
    );
    sessions::delete(&db, a.id).await.unwrap();
    assert!(sessions::find(&db, a.id).await.unwrap().is_none());
}

#[tokio::test]
async fn update_tokens_changes_only_the_tokens() {
    let db = common::database().await;
    let acc = account(&db).await;
    let s = sessions::insert(&db, new("h", acc, "2024-06-01T00:00:00Z"))
        .await
        .unwrap();
    let u = sessions::update_tokens(
        &db,
        s.id,
        "a2".into(),
        at("2024-01-02T00:00:00Z"),
        "r2".into(),
        at("2024-07-01T00:00:00Z"),
    )
    .await
    .unwrap();
    assert_eq!(
        (u.access_token.as_str(), u.refresh_token.as_str()),
        ("a2", "r2")
    );
    assert_eq!(u.refresh_expires_at, at("2024-07-01T00:00:00Z"));
    assert_eq!(
        (u.id, u.token_hash.as_str(), u.account_id),
        (s.id, "h", acc)
    );
}

#[tokio::test]
async fn deleting_by_hash_spares_other_accounts_sessions() {
    let db = common::database().await;
    let acc = account(&db).await;
    let other = accounts::upsert(&db, "b2", "B", None, None, at("2024-01-01T00:00:00Z"))
        .await
        .unwrap()
        .id;
    sessions::insert(&db, new("x", acc, "2024-06-01T00:00:00Z"))
        .await
        .unwrap();
    sessions::insert(&db, new("y", other, "2024-06-01T00:00:00Z"))
        .await
        .unwrap();
    sessions::delete_by_token_hash(&db, "x").await.unwrap();
    assert!(
        sessions::find_by_token_hash(&db, "y")
            .await
            .unwrap()
            .is_some()
    );
}
