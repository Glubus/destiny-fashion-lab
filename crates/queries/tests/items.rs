mod common;

use common::{database, item};
use entities::items::ActiveModel;
use queries::items::{self, Search};
use sea_orm::{ActiveValue::Set, EntityTrait as _};

fn with(mut row: ActiveModel, edit: impl FnOnce(&mut ActiveModel)) -> ActiveModel {
    edit(&mut row);
    row
}

fn look(row: ActiveModel, key: &str, season: Option<i64>) -> ActiveModel {
    with(row, |row| {
        row.look_key = Set(key.to_owned());
        row.season = Set(season);
    })
}

async fn found(db: &sea_orm::DatabaseConnection, search: &Search<'_>) -> Vec<i64> {
    items::search(db, search, 1, 100)
        .await
        .expect("search")
        .items
        .into_iter()
        .map(|summary| summary.hash)
        .collect()
}

#[tokio::test]
async fn a_search_keeps_the_newest_item_of_each_look() {
    let db = database().await;
    items::replace_all(
        &db,
        vec![
            // One look over three seasons; the hash breaks the tie of 3.
            look(item(10, "Old"), "a", Some(1)),
            look(item(11, "Reissue"), "a", Some(3)),
            look(item(12, "Latest reissue"), "a", Some(3)),
            // A season-less item is older than any season.
            look(item(13, "Season unknown"), "a", None),
            // Another look.
            look(item(20, "Other"), "b", Some(2)),
            // No key: each stands alone.
            item(30, "Plain one"),
            item(31, "Plain two"),
        ],
    )
    .await
    .expect("seed");

    let mut hashes = found(&db, &Search::default()).await;
    hashes.sort_unstable();
    assert_eq!(hashes, [12, 20, 30, 31]);
}

#[tokio::test]
async fn a_search_sorts_by_name_then_hash_and_pages() {
    let db = database().await;
    items::replace_all(
        &db,
        vec![
            item(3, "B"),
            item(2, "B"),
            item(1, "C"),
            item(4, "A"),
            item(5, "D"),
        ],
    )
    .await
    .expect("seed");

    let page = items::search(&db, &Search::default(), 2, 2)
        .await
        .expect("search");
    assert_eq!(
        page.items.iter().map(|i| i.hash).collect::<Vec<_>>(),
        [3, 1]
    );
    assert_eq!(
        (page.page_size, page.total_items, page.total_pages),
        (2, 5, 3)
    );
    // A page size of 0 reads as 1, a page past the end is empty.
    let page = items::search(&db, &Search::default(), 9, 0)
        .await
        .expect("search");
    assert!(page.items.is_empty());
    assert_eq!((page.page_size, page.total_pages), (1, 5));
}

#[tokio::test]
async fn a_class_filter_keeps_what_fits_every_class() {
    let db = database().await;
    let shader = with(item(2, "Shader"), |row| {
        row.kind = Set("shader".to_owned());
        row.class = Set(None);
        row.slot = Set(None);
    });
    let hunter = with(item(3, "Hunter helm"), |row| {
        row.class = Set(Some("hunter".to_owned()));
    });
    items::replace_all(&db, vec![item(1, "Titan helm"), shader, hunter])
        .await
        .expect("seed");

    let titan = Search {
        class: Some("titan"),
        ..Search::default()
    };
    assert_eq!(found(&db, &titan).await, [2, 1]);
    let helmets = Search {
        slot: Some("helmet"),
        kind: Some("armor"),
        ..Search::default()
    };
    assert_eq!(found(&db, &helmets).await, [3, 1]);
    let only = Search {
        only: Some(&[3, 2, 99]),
        ..Search::default()
    };
    assert_eq!(found(&db, &only).await, [3, 2]);
    let nothing = Search {
        only: Some(&[]),
        ..Search::default()
    };
    assert!(found(&db, &nothing).await.is_empty());
}

#[tokio::test]
async fn a_name_search_matches_a_part_and_takes_wildcards_literally() {
    let db = database().await;
    items::replace_all(
        &db,
        vec![
            item(1, "Choir of One"),
            item(2, "100% Wool"),
            item(3, "100 Wool"),
            item(4, "Snake_case"),
            item(5, "Snakecase"),
            item(6, r"Back\slash"),
        ],
    )
    .await
    .expect("seed");
    let by = |name| Search {
        name: Some(name),
        ..Search::default()
    };

    assert_eq!(found(&db, &by("choir")).await, [1]);
    assert_eq!(found(&db, &by("  of one ")).await, [1]);
    assert_eq!(found(&db, &by("0% w")).await, [2]);
    assert_eq!(found(&db, &by("e_c")).await, [4]);
    assert_eq!(found(&db, &by(r"k\s")).await, [6]);
    // A blank search asks nothing.
    assert_eq!(found(&db, &by("   ")).await.len(), 6);
}

#[tokio::test]
async fn a_name_search_reads_its_first_64_characters() {
    let db = database().await;
    let long = "x".repeat(64);
    items::replace_all(&db, vec![item(1, &format!("{long} tail"))])
        .await
        .expect("seed");
    let query = format!("{long} not the tail");
    let search = Search {
        name: Some(&query),
        ..Search::default()
    };
    assert_eq!(found(&db, &search).await, [1]);
}

#[tokio::test]
async fn replace_all_swaps_the_catalog_in_batches() {
    let db = database().await;
    items::replace_all(&db, vec![item(1, "Old")])
        .await
        .expect("seed");
    // More rows than one insert statement takes.
    let rows: Vec<_> = (100..1105).map(|hash| item(hash, "New")).collect();
    items::replace_all(&db, rows).await.expect("replace");

    let stored = entities::items::Entity::find()
        .all(&db)
        .await
        .expect("rows");
    assert_eq!(stored.len(), 1005);
    assert!(stored.iter().all(|row| row.name == "New"));
}

#[tokio::test]
async fn lookups_by_hash_leave_unknown_hashes_out() {
    let db = database().await;
    let mut icon = item(2, "Icon");
    icon.icon = Set(Some("/common/icon.png".to_owned()));
    icon.collectible_hash = Set(Some(77));
    icon.look_key = Set("k".to_owned());
    items::replace_all(&db, vec![item(1, "One"), icon])
        .await
        .expect("seed");

    assert_eq!(
        items::find(&db, 1).await.expect("find").map(|i| i.name),
        Some("One".to_owned())
    );
    assert!(items::find(&db, 3).await.expect("find").is_none());
    let mut many: Vec<_> = items::find_many(&db, &[2, 1, 3])
        .await
        .expect("find")
        .into_iter()
        .map(|i| i.hash)
        .collect();
    many.sort_unstable();
    assert_eq!(many, [1, 2]);
    let summaries = items::summaries(&db, &[2]).await.expect("summaries");
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].icon.as_deref(), Some("/common/icon.png"));

    let mut looks = items::looks(&db).await.expect("looks");
    looks.sort();
    assert_eq!(
        looks,
        [(1, None, String::new()), (2, Some(77), "k".to_owned())]
    );
    let files = items::assets_and_icons(&db).await.expect("files");
    assert_eq!(files.len(), 2);
}
