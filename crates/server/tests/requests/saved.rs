//! Saving other people's outfits, a creator's page, and deleting one's own outfits.

use std::{
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};

use axum::http::{HeaderName, HeaderValue};
use base64::{Engine, engine::general_purpose::STANDARD};
use bungie::{Memberships, Tokens};
use loco_rs::{TestServer, app::AppContext, testing::prelude::*};
use sea_orm::{ActiveModelTrait, ActiveValue};
use serde_json::{Value, json};
use serial_test::serial;
use server::{
    app::App,
    models::{accounts, outfits, sessions},
};

use crate::fixtures::webp;
use server::models::accounts::ModelExt as _;
use server::models::sessions::ModelExt as _;

fn outfit(name: &str, listed: bool) -> Value {
    json!({
        "name": name,
        "listed": listed,
        "payload": { "v": 1, "class": "titan", "body": "male", "slots": {} },
    })
}

/// A signed-in account: its id and the `Cookie` header of its session.
pub(super) struct Visitor {
    pub(super) id: i64,
    pub(super) cookie: HeaderValue,
}

pub(super) async fn sign_in(ctx: &AppContext, bungie_id: &str, name: &str) -> Visitor {
    let memberships = Memberships {
        destiny: None,
        display_name: name.to_owned(),
    };
    let account = accounts::Model::sign_in(&ctx.db, bungie_id, &memberships)
        .await
        .expect("account");
    let tokens = Tokens {
        access_token: "access".to_owned(),
        expires_in: 3600,
        refresh_token: "refresh".to_owned(),
        refresh_expires_in: 7_776_000,
        membership_id: bungie_id.to_owned(),
    };
    let (_, token) = sessions::Model::open(&ctx.db, account.id, &tokens)
        .await
        .expect("session");
    Visitor {
        id: account.id,
        cookie: HeaderValue::from_str(&format!("dfl_session={token}")).expect("cookie"),
    }
}

pub(super) fn cookie() -> HeaderName {
    HeaderName::from_static("cookie")
}

/// Saves `body` as `visitor`: only a signed-in account can.
pub(super) async fn create_as(request: &TestServer, visitor: &Visitor, body: &Value) -> String {
    let created = request
        .post("/api/outfits")
        .add_header(cookie(), visitor.cookie.clone())
        .json(body)
        .await;
    assert_eq!(created.status_code(), 201, "{}", created.text());
    created.json::<Value>()["code"]
        .as_str()
        .expect("code")
        .to_owned()
}

/// An outfit saved back when signing in was not needed: it has no author.
/// Only the database can make one now; the code is what people shared.
pub(super) async fn legacy_outfit(ctx: &AppContext, name: &str, listed: bool) -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let code = format!("Legacy{:02}", NEXT.fetch_add(1, Ordering::Relaxed));
    outfits::ActiveModel {
        code: ActiveValue::Set(code.clone()),
        name: ActiveValue::Set(name.to_owned()),
        payload: ActiveValue::Set(json!({ "v": 1, "class": "titan", "body": "male", "slots": {} })),
        owner_id: ActiveValue::Set(None),
        listed: ActiveValue::Set(listed),
        class: ActiveValue::Set("titan".to_owned()),
        body: ActiveValue::Set("male".to_owned()),
        ..Default::default()
    }
    .insert(&ctx.db)
    .await
    .expect("legacy outfit");
    code
}

async fn put(request: &TestServer, visitor: &Visitor, code: &str) -> u16 {
    request
        .put(&format!("/api/me/saved/{code}"))
        .add_header(cookie(), visitor.cookie.clone())
        .await
        .status_code()
        .as_u16()
}

async fn delete(request: &TestServer, visitor: &Visitor, code: &str) -> u16 {
    request
        .delete(&format!("/api/me/saved/{code}"))
        .add_header(cookie(), visitor.cookie.clone())
        .await
        .status_code()
        .as_u16()
}

async fn saved(request: &TestServer, visitor: &Visitor, query: &str) -> Value {
    let response = request
        .get(&format!("/api/me/saved{query}"))
        .add_header(cookie(), visitor.cookie.clone())
        .await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    response.json()
}

fn codes(page: &Value) -> Vec<&str> {
    page["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["code"].as_str().expect("code"))
        .collect()
}

#[tokio::test]
#[serial]
async fn saving_needs_a_session_and_a_known_outfit() {
    request::<App, _, _>(|request, ctx| async move {
        let owner = sign_in(&ctx, "4611686000", "Owner#1").await;
        let code = create_as(&request, &owner, &outfit("Frost", false)).await;
        for response in [
            request.get("/api/me/saved").await,
            request.get("/api/me/saved-codes").await,
            request.put(&format!("/api/me/saved/{code}")).await,
            request.delete(&format!("/api/me/saved/{code}")).await,
        ] {
            assert_eq!(response.status_code(), 401);
        }
        // A cookie nobody holds is no session.
        let stale = request
            .put(&format!("/api/me/saved/{code}"))
            .add_header(cookie(), HeaderValue::from_static("dfl_session=gone"))
            .await;
        assert_eq!(stale.status_code(), 401);

        let visitor = sign_in(&ctx, "4611686018", "Osef#1234").await;
        assert_eq!(put(&request, &visitor, "AAAAAAAA").await, 404);
        assert_eq!(delete(&request, &visitor, "AAAAAAAA").await, 404);
        assert_eq!(saved(&request, &visitor, "").await["total_items"], 0);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn outfits_count_the_accounts_that_saved_them() {
    request::<App, _, _>(|request, ctx| async move {
        let owner = sign_in(&ctx, "4611686000", "Owner#1").await;
        let code = create_as(&request, &owner, &outfit("Frost", true)).await;
        let first = sign_in(&ctx, "4611686018", "Osef#1234").await;
        let second = sign_in(&ctx, "4611686019", "Coloc#5678").await;
        let saves = || async {
            let shown = request
                .get(&format!("/api/outfits/{code}"))
                .await
                .json::<Value>();
            let listed = request.get("/api/outfits").await.json::<Value>();
            (shown["saves"].clone(), listed["items"][0]["saves"].clone())
        };
        assert_eq!(saves().await, (json!(0), json!(0)));

        assert_eq!(put(&request, &first, &code).await, 204);
        assert_eq!(put(&request, &second, &code).await, 204);
        // Saving twice is one save.
        assert_eq!(put(&request, &second, &code).await, 204);
        assert_eq!(saves().await, (json!(2), json!(2)));

        assert_eq!(delete(&request, &first, &code).await, 204);
        assert_eq!(saves().await, (json!(1), json!(1)));
        assert_eq!(saved(&request, &second, "").await["items"][0]["saves"], 1);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn saved_outfits_are_listed_newest_saved_first_and_unsaved_idempotently() {
    request::<App, _, _>(|request, ctx| async move {
        let visitor = sign_in(&ctx, "4611686018", "Osef#1234").await;
        let first = create_as(&request, &visitor, &outfit("First", true)).await;
        let second = create_as(&request, &visitor, &outfit("Second", true)).await;
        // Unlisted, yet saved by whoever has its code.
        let hidden = create_as(&request, &visitor, &outfit("Hidden", false)).await;

        assert_eq!(put(&request, &visitor, &first).await, 204);
        assert_eq!(put(&request, &visitor, &hidden).await, 204);
        assert_eq!(put(&request, &visitor, &second).await, 204);
        // Again: nothing changes, not the order either.
        assert_eq!(put(&request, &visitor, &first).await, 204);

        let all = saved(&request, &visitor, "").await;
        assert_eq!(
            codes(&all),
            [second.as_str(), hidden.as_str(), first.as_str()]
        );
        assert_eq!(all["total_items"], 3);
        let names: Vec<&str> = all["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|item| item["name"].as_str().expect("name"))
            .collect();
        assert_eq!(names, ["Second", "Hidden", "First"]);
        let listed_codes: Value = request
            .get("/api/me/saved-codes")
            .add_header(cookie(), visitor.cookie.clone())
            .await
            .json();
        assert_eq!(listed_codes, json!([second, hidden, first]));

        let paged = saved(&request, &visitor, "?page=2&page_size=2").await;
        assert_eq!(codes(&paged), [first.as_str()]);
        assert_eq!(paged["total_pages"], 2);

        // Somebody else's list is their own.
        let other = sign_in(&ctx, "4611686019", "Other#1").await;
        assert_eq!(saved(&request, &other, "").await["total_items"], 0);

        assert_eq!(delete(&request, &visitor, &hidden).await, 204);
        assert_eq!(delete(&request, &visitor, &hidden).await, 204);
        let rest = saved(&request, &visitor, "").await;
        assert_eq!(codes(&rest), [second.as_str(), first.as_str()]);
        // Saved again after being dropped, it is the newest.
        assert_eq!(put(&request, &visitor, &first).await, 204);
        assert_eq!(delete(&request, &visitor, &first).await, 204);
        assert_eq!(put(&request, &visitor, &first).await, 204);
        let rest = saved(&request, &visitor, "").await;
        assert_eq!(codes(&rest), [first.as_str(), second.as_str()]);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn the_author_filter_shows_only_listed_outfits_of_that_creator() {
    request::<App, _, _>(|request, ctx| async move {
        let creator = sign_in(&ctx, "4611686018", "Osef#1234").await;
        let mine = create_as(&request, &creator, &outfit("Mine", true)).await;
        let secret = create_as(&request, &creator, &outfit("Secret", false)).await;
        let anonymous = legacy_outfit(&ctx, "Nobody's", true).await;

        let by_creator: Value = request
            .get(&format!("/api/outfits?author={}", creator.id))
            .await
            .json();
        assert_eq!(codes(&by_creator), [mine.as_str()]);
        assert_eq!(by_creator["total_items"], 1);
        assert_eq!(by_creator["items"][0]["author"], "Osef#1234");
        assert_eq!(by_creator["items"][0]["author_id"], creator.id);

        // The whole gallery says who made each outfit, if anybody.
        let gallery: Value = request.get("/api/outfits").await.json();
        assert_eq!(codes(&gallery), [anonymous.as_str(), mine.as_str()]);
        assert_eq!(gallery["items"][0]["author_id"], Value::Null);
        assert_eq!(gallery["items"][1]["author_id"], creator.id);
        let shown: Value = request.get(&format!("/api/outfits/{secret}")).await.json();
        assert_eq!(shown["author_id"], creator.id);

        let nobody: Value = request.get("/api/outfits?author=999999").await.json();
        assert_eq!(nobody["total_items"], 0);
        let junk = request.get("/api/outfits?author=someone").await;
        assert_eq!(junk.status_code(), 400);

        // The pages: the author's name links to theirs, which lists the same.
        let html = request.get("/gallery").await.text();
        assert!(
            html.contains(&format!(r#"href="/creator/{}""#, creator.id)),
            "{html}"
        );
        let page = request.get(&format!("/creator/{}", creator.id)).await;
        page.assert_status_ok();
        let html = page.text();
        assert!(html.contains("Osef#1234"), "{html}");
        assert!(html.contains("Mine"), "{html}");
        assert!(!html.contains("Secret"), "{html}");
        assert!(!html.contains("Nobody"), "{html}");
    })
    .await;
}

async fn remove(request: &TestServer, visitor: Option<&Visitor>, code: &str) -> u16 {
    let mut delete = request.delete(&format!("/api/outfits/{code}"));
    if let Some(visitor) = visitor {
        delete = delete.add_header(cookie(), visitor.cookie.clone());
    }
    delete.await.status_code().as_u16()
}

async fn mine(request: &TestServer, visitor: &Visitor, query: &str) -> Value {
    let response = request
        .get(&format!("/api/me/outfits{query}"))
        .add_header(cookie(), visitor.cookie.clone())
        .await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    response.json()
}

#[tokio::test]
#[serial]
async fn only_the_author_deletes_an_outfit() {
    request::<App, _, _>(|request, ctx| async move {
        let author = sign_in(&ctx, "4611686018", "Osef#1234").await;
        let other = sign_in(&ctx, "4611686019", "Other#1").await;
        let owned = create_as(&request, &author, &outfit("Mine", true)).await;
        let anonymous = legacy_outfit(&ctx, "Nobody's", true).await;

        assert_eq!(remove(&request, None, &owned).await, 401);
        let stale = request
            .delete(&format!("/api/outfits/{owned}"))
            .add_header(cookie(), HeaderValue::from_static("dfl_session=gone"))
            .await;
        assert_eq!(stale.status_code(), 401);
        assert_eq!(remove(&request, Some(&other), &owned).await, 403);
        assert_eq!(remove(&request, Some(&author), "AAAAAAAA").await, 404);
        // Saved before sign-in was required, an outfit has no author to delete it.
        assert_eq!(remove(&request, Some(&author), &anonymous).await, 403);
        assert_eq!(remove(&request, Some(&other), &anonymous).await, 403);
        for code in [&owned, &anonymous] {
            let read = request.get(&format!("/api/outfits/{code}")).await;
            assert_eq!(read.status_code(), 200, "{code} is still there");
        }

        assert_eq!(remove(&request, Some(&author), &owned).await, 204);
        let gone = request.get(&format!("/api/outfits/{owned}")).await;
        assert_eq!(gone.status_code(), 404);
        assert_eq!(remove(&request, Some(&author), &owned).await, 404);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn deleting_an_outfit_removes_its_favorites_and_its_image() {
    request::<App, _, _>(|request, ctx| async move {
        let author = sign_in(&ctx, "4611686018", "Osef#1234").await;
        let fan = sign_in(&ctx, "4611686019", "Fan#1").await;
        let mut body = outfit("Frost", true);
        body["image"] = json!(STANDARD.encode(webp(1200, 630, 1000)));
        let code = create_as(&request, &author, &body).await;
        let kept = create_as(&request, &author, &outfit("Kept", true)).await;
        assert_eq!(put(&request, &fan, &code).await, 204);
        assert_eq!(put(&request, &fan, &kept).await, 204);
        let image = format!("outfit-images/{code}.webp");
        let image = Path::new(&image);
        assert!(ctx.storage.exists(image).await.expect("exists"));

        assert_eq!(remove(&request, Some(&author), &code).await, 204);

        assert!(!ctx.storage.exists(image).await.expect("exists"));
        let image = request.get(&format!("/api/outfits/{code}/image")).await;
        assert_eq!(image.status_code(), 404);
        assert_eq!(codes(&saved(&request, &fan, "").await), [kept.as_str()]);
        assert_eq!(
            request
                .get("/api/me/saved-codes")
                .add_header(cookie(), fan.cookie.clone())
                .await
                .json::<Value>(),
            json!([kept])
        );
        assert_eq!(codes(&mine(&request, &author, "").await), [kept.as_str()]);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn deleting_an_outfit_whose_image_is_gone_still_works() {
    request::<App, _, _>(|request, ctx| async move {
        let author = sign_in(&ctx, "4611686018", "Osef#1234").await;
        let mut body = outfit("Frost", true);
        body["image"] = json!(STANDARD.encode(webp(1200, 630, 1000)));
        let code = create_as(&request, &author, &body).await;
        let image = format!("outfit-images/{code}.webp");
        let image = Path::new(&image);
        ctx.storage.delete(image).await.expect("delete the file");

        assert_eq!(remove(&request, Some(&author), &code).await, 204);
        assert_eq!(mine(&request, &author, "").await["total_items"], 0);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn my_outfits_are_listed_and_unlisted_newest_first_and_only_mine() {
    request::<App, _, _>(|request, ctx| async move {
        assert_eq!(request.get("/api/me/outfits").await.status_code(), 401);

        let author = sign_in(&ctx, "4611686018", "Osef#1234").await;
        let other = sign_in(&ctx, "4611686019", "Other#1").await;
        let first = create_as(&request, &author, &outfit("First", true)).await;
        let hidden = create_as(&request, &author, &outfit("Hidden", false)).await;
        let _theirs = create_as(&request, &other, &outfit("Theirs", true)).await;
        let _anonymous = legacy_outfit(&ctx, "Nobody's", true).await;
        let third = create_as(&request, &author, &outfit("Third", true)).await;
        // Favorites are not creations.
        assert_eq!(put(&request, &author, &_theirs).await, 204);

        let all = mine(&request, &author, "").await;
        assert_eq!(
            codes(&all),
            [third.as_str(), hidden.as_str(), first.as_str()]
        );
        assert_eq!(all["total_items"], 3);
        let listed: Vec<bool> = all["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|item| item["listed"].as_bool().expect("listed"))
            .collect();
        assert_eq!(listed, [true, false, true]);
        assert_eq!(all["items"][0]["author_id"], author.id);
        assert!(all["items"][0]["look"].is_array());

        let owned: Value = request
            .get("/api/me/outfit-codes")
            .add_header(cookie(), author.cookie.clone())
            .await
            .json();
        assert_eq!(owned, json!([third, hidden, first]));
        assert_eq!(request.get("/api/me/outfit-codes").await.status_code(), 401);

        let paged = mine(&request, &author, "?page=2&page_size=2").await;
        assert_eq!(codes(&paged), [first.as_str()]);
        assert_eq!(paged["total_pages"], 2);

        assert_eq!(mine(&request, &other, "").await["total_items"], 1);
        // The gallery still shows only what is listed.
        let gallery: Value = request.get("/api/outfits").await.json();
        assert!(!codes(&gallery).contains(&hidden.as_str()));
    })
    .await;
}
