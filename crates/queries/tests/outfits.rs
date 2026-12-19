mod common;

use common::database;
use entities::{accounts, outfits as rows, saved_outfits};
use queries::outfits::{self, Gallery, NewOutfit};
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

struct Spec {
    code: &'static str,
    owner: i64,
    listed: bool,
    class: &'static str,
}

async fn outfit(db: &DatabaseConnection, spec: &Spec) -> rows::Model {
    outfits::insert(
        db,
        &NewOutfit {
            code: spec.code,
            name: spec.code,
            payload: &json!({}),
            owner_id: spec.owner,
            listed: spec.listed,
            class: spec.class,
            body: "a",
            image_key: None,
        },
    )
    .await
    .expect("insert")
    .expect("code free")
}

fn spec(code: &'static str, owner: i64) -> Spec {
    Spec {
        code,
        owner,
        listed: true,
        class: "titan",
    }
}

async fn codes(page: queries::Page<rows::Model>) -> Vec<String> {
    page.items.into_iter().map(|row| row.code).collect()
}

#[tokio::test]
async fn a_taken_code_is_none_and_keeps_the_first_outfit() {
    let db = database().await;
    let owner = account(&db, "a").await;
    let first = outfit(&db, &spec("code", owner)).await;
    let again = outfits::insert(
        &db,
        &NewOutfit {
            code: "code",
            name: "other",
            payload: &json!({}),
            owner_id: owner,
            listed: true,
            class: "titan",
            body: "a",
            image_key: None,
        },
    )
    .await
    .expect("insert");
    assert!(again.is_none());
    let kept = outfits::find_by_code(&db, "code").await.expect("find");
    assert_eq!(kept.expect("kept").id, first.id);
    assert!(
        outfits::find_by_code(&db, "nope")
            .await
            .expect("find")
            .is_none()
    );
}

#[tokio::test]
async fn counters_move_one_outfit_only() {
    let db = database().await;
    let owner = account(&db, "a").await;
    let one = outfit(&db, &spec("one", owner)).await;
    let two = outfit(&db, &spec("two", owner)).await;
    outfits::add_view(&db, one.id).await.expect("view");
    outfits::add_view(&db, one.id).await.expect("view");
    outfits::add_wear(&db, "one").await.expect("wear");
    outfits::add_wear(&db, "unknown").await.expect("wear");
    let one = outfits::find_by_code(&db, "one").await.unwrap().unwrap();
    let two_now = outfits::find_by_code(&db, "two").await.unwrap().unwrap();
    assert_eq!((one.views, one.wears), (2, 1));
    assert_eq!((two_now.views, two_now.wears), (two.views, two.wears));
    assert_eq!(outfits::count_owned(&db, owner).await.expect("count"), 2);
    assert_eq!(outfits::count_owned(&db, owner + 99).await.unwrap(), 0);
}

#[tokio::test]
async fn the_gallery_lists_only_listed_outfits_and_filters() {
    let db = database().await;
    let a = account(&db, "a").await;
    let b = account(&db, "b").await;
    outfit(&db, &spec("a-titan", a)).await;
    outfit(
        &db,
        &Spec {
            class: "hunter",
            ..spec("a-hunter", a)
        },
    )
    .await;
    outfit(
        &db,
        &Spec {
            listed: false,
            ..spec("a-hidden", a)
        },
    )
    .await;
    outfit(&db, &spec("b-titan", b)).await;

    let all = outfits::gallery(&db, &Gallery::default(), 1, 10)
        .await
        .unwrap();
    assert_eq!(all.total_items, 3);
    // Newest first: equal dates fall back to the highest id.
    assert_eq!(codes(all).await, ["b-titan", "a-hunter", "a-titan"]);

    let by_a = Gallery {
        author: Some(a),
        ..Gallery::default()
    };
    let page = outfits::gallery(&db, &by_a, 1, 10).await.unwrap();
    assert_eq!(codes(page).await, ["a-hunter", "a-titan"]);

    let hunters = Gallery {
        class: Some("hunter"),
        ..Gallery::default()
    };
    let page = outfits::gallery(&db, &hunters, 1, 10).await.unwrap();
    assert_eq!(codes(page).await, ["a-hunter"]);
}

#[tokio::test]
async fn the_gallery_searches_names_tags_and_creators() {
    let db = database().await;
    let osef = account(&db, "Osef").await;
    let other = account(&db, "Other").await;
    let frost = outfit(&db, &spec("frost-hunter", osef)).await;
    let ember = outfit(&db, &spec("ember", other)).await;
    outfit(
        &db,
        &Spec {
            listed: false,
            ..spec("frost-hidden", osef)
        },
    )
    .await;
    queries::outfit_tags::replace(&db, frost.id, &["iron-banner".to_owned()])
        .await
        .unwrap();
    queries::outfit_tags::replace(&db, ember.id, &["frost".to_owned(), "100%".to_owned()])
        .await
        .unwrap();

    let find = |search| {
        let db = &db;
        async move {
            let gallery = Gallery {
                search: Some(search),
                ..Gallery::default()
            };
            let page = outfits::gallery(db, &gallery, 1, 10).await.unwrap();
            let mut codes = codes(page).await;
            codes.sort();
            codes
        }
    };
    // A name, a tag or a creator's name; listed outfits only.
    assert_eq!(find("frost").await, ["ember", "frost-hunter"]);
    assert_eq!(find("BANNER").await, ["frost-hunter"]);
    assert_eq!(find("osef").await, ["frost-hunter"]);
    // Every word must match, each wherever it can.
    assert_eq!(find("frost osef").await, ["frost-hunter"]);
    assert_eq!(find("frost nothing").await, Vec::<String>::new());
    // `#` is a tag only, `@` a creator only.
    assert_eq!(find("#frost").await, ["ember"]);
    assert_eq!(find("@frost").await, Vec::<String>::new());
    assert_eq!(find("@oth").await, ["ember"]);
    // Wildcards are letters.
    assert_eq!(find("%").await, ["ember"]);
    assert_eq!(find("_").await, Vec::<String>::new());
    assert_eq!(find("#").await.len(), 2);
}

#[tokio::test]
async fn popular_sorts_by_views_then_newest_and_pages() {
    let db = database().await;
    let a = account(&db, "a").await;
    let first = outfit(&db, &spec("first", a)).await;
    outfit(&db, &spec("second", a)).await;
    outfit(&db, &spec("third", a)).await;
    outfits::add_view(&db, first.id).await.unwrap();

    let popular = Gallery {
        popular: true,
        ..Gallery::default()
    };
    let page = outfits::gallery(&db, &popular, 1, 2).await.unwrap();
    assert_eq!(
        (page.total_items, page.total_pages, page.page_size),
        (3, 2, 2)
    );
    assert_eq!(codes(page).await, ["first", "third"]);
    let page = outfits::gallery(&db, &popular, 2, 2).await.unwrap();
    assert_eq!(codes(page).await, ["second"]);
    // Past the end is empty, and a zero page size reads as 1.
    let page = outfits::gallery(&db, &popular, 9, 2).await.unwrap();
    assert!(page.items.is_empty());
    let page = outfits::gallery(&db, &popular, 1, 0).await.unwrap();
    assert_eq!((page.page_size, page.items.len()), (1, 1));
}

#[tokio::test]
async fn an_owner_sees_unlisted_outfits_newest_first() {
    let db = database().await;
    let a = account(&db, "a").await;
    let b = account(&db, "b").await;
    outfit(&db, &spec("old", a)).await;
    outfit(&db, &spec("other", b)).await;
    outfit(
        &db,
        &Spec {
            listed: false,
            ..spec("new", a)
        },
    )
    .await;
    let page = outfits::owned_by(&db, a, 1, 10).await.unwrap();
    assert_eq!(page.total_items, 2);
    assert_eq!(codes(page).await, ["new", "old"]);
    assert_eq!(outfits::codes_owned(&db, a).await.unwrap(), ["new", "old"]);
}

#[tokio::test]
async fn delete_removes_the_outfit_once_its_saves_are_gone() {
    let db = database().await;
    let a = account(&db, "a").await;
    let kept = outfit(&db, &spec("kept", a)).await;
    let gone = outfit(&db, &spec("gone", a)).await;
    saved_outfits::ActiveModel {
        account_id: Set(a),
        outfit_id: Set(gone.id),
        ..Default::default()
    }
    .insert(&db)
    .await
    .unwrap();
    queries::saved_outfits::delete_of_outfit(&db, gone.id)
        .await
        .unwrap();
    outfits::delete(&db, gone.id).await.unwrap();
    let left = rows::Entity::find().all(&db).await.unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, kept.id);
    assert!(
        saved_outfits::Entity::find()
            .all(&db)
            .await
            .unwrap()
            .is_empty()
    );
}
