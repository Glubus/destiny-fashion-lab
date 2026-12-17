//! The social side of shared outfits: likes, comments and tags, on both
//! doors (the REST routes and the server functions), and the gallery's tag
//! filter.

use std::sync::atomic::{AtomicUsize, Ordering};

use axum::http::HeaderValue;
use dfl_types::{
    error::{ErrorBody, ErrorCode},
    social::Social,
};
use loco_rs::{TestServer, app::AppContext, testing::prelude::*};
use sea_orm::{
    ActiveModelTrait as _, ActiveValue::Set, ColumnTrait as _, EntityTrait as _,
    PaginatorTrait as _, QueryFilter as _,
};
use serde_json::{Value, json};
use serial_test::serial;
use server::app::App;
use wardrobe::{moderation, outfits};

use super::saved::{Visitor, cookie, sign_in};

/// An outfit of `owner`, in the database: its id and share code.
async fn outfit_of(ctx: &AppContext, owner: i64, name: &str, listed: bool) -> (i64, String) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let code = format!("Social{:04}", NEXT.fetch_add(1, Ordering::Relaxed));
    let outfit = outfits::ActiveModel {
        code: Set(code.clone()),
        name: Set(name.to_owned()),
        payload: Set(json!({ "v": 1, "class": "titan", "body": "male", "slots": {} })),
        owner_id: Set(Some(owner)),
        listed: Set(listed),
        class: Set("titan".to_owned()),
        body: Set("male".to_owned()),
        ..Default::default()
    }
    .insert(&ctx.db)
    .await
    .expect("outfit");
    (outfit.id, code)
}

async fn get_social(request: &TestServer, code: &str) -> Value {
    let response = request.get(&format!("/api/outfits/{code}/social")).await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    response.json()
}

async fn rpc_social(request: &TestServer, visitor: Option<&Visitor>, code: &str) -> Value {
    let query = serde_qs::to_string(&json!({ "code": code })).expect("query");
    let mut call = request.get(&format!("/rpc/outfit_social?{query}"));
    if let Some(visitor) = visitor {
        call = call.add_header(cookie(), visitor.cookie.clone());
    }
    let response = call.await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    response.json()
}

async fn like(request: &TestServer, visitor: &Visitor, code: &str, liked: bool) -> Value {
    let call = if liked {
        request.put(&format!("/api/outfits/{code}/like"))
    } else {
        request.delete(&format!("/api/outfits/{code}/like"))
    };
    let response = call.add_header(cookie(), visitor.cookie.clone()).await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    response.json()
}

async fn comment(
    request: &TestServer,
    visitor: &Visitor,
    code: &str,
    body: &str,
) -> axum_test::TestResponse {
    request
        .post(&format!("/api/outfits/{code}/comments"))
        .add_header(cookie(), visitor.cookie.clone())
        .json(&json!({ "body": body }))
        .await
}

async fn tags(
    request: &TestServer,
    visitor: &Visitor,
    code: &str,
    tags: &[&str],
) -> axum_test::TestResponse {
    request
        .put(&format!("/api/outfits/{code}/tags"))
        .add_header(cookie(), visitor.cookie.clone())
        .json(&json!({ "tags": tags }))
        .await
}

fn refusal_code(response: &axum_test::TestResponse) -> ErrorCode {
    response.json::<ErrorBody>().error
}

fn social(body: &Value) -> Social {
    serde_json::from_value(body.clone()).expect("a social body")
}

/// A word taken from the vendored English list at runtime, one the matcher
/// refuses: never written down here.
fn a_banned_word() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../wardrobe/data/banned/en.txt"
    );
    let list = std::fs::read_to_string(path).expect("the English list");
    list.lines()
        .map(str::trim)
        .find(|entry| {
            entry.len() >= 5
                && entry.chars().all(|c| c.is_ascii_alphabetic())
                && !moderation::is_clean(entry)
        })
        .map(str::to_owned)
        .expect("the English list has a long entry")
}

#[tokio::test]
#[serial]
async fn social_reads_are_open_private_and_writes_need_a_session() {
    request::<App, _, _>(|request, ctx| async move {
        let owner = sign_in(&ctx, "4611686021", "Owner#1").await;
        let (_id, code) = outfit_of(&ctx, owner.id, "Frost", true).await;

        let response = request.get(&format!("/api/outfits/{code}/social")).await;
        assert_eq!(response.status_code(), 200, "{}", response.text());
        assert_eq!(response.header("cache-control"), "private, no-store");
        let body = social(&response.json());
        assert_eq!(
            body,
            Social {
                likes: 0,
                liked: false,
                comments: Vec::new(),
                comment_count: 0,
                tags: Vec::new(),
                can_edit_tags: false,
            }
        );
        // The function answers the same body, also without a session.
        assert_eq!(social(&rpc_social(&request, None, &code).await), body);
        let by_rpc = request
            .get(&format!(
                "/rpc/outfit_social?{}",
                serde_qs::to_string(&json!({ "code": code })).expect("query")
            ))
            .await;
        assert_eq!(by_rpc.header("cache-control"), "private, no-store");

        // Every write needs a session.
        for response in [
            request.put(&format!("/api/outfits/{code}/like")).await,
            request.delete(&format!("/api/outfits/{code}/like")).await,
            request
                .post(&format!("/api/outfits/{code}/comments"))
                .json(&json!({ "body": "hello" }))
                .await,
            request.delete("/api/comments/1").await,
            request
                .put(&format!("/api/outfits/{code}/tags"))
                .json(&json!({ "tags": ["void"] }))
                .await,
        ] {
            assert_eq!(response.status_code(), 401, "{}", response.text());
        }
        let stale = request
            .put(&format!("/api/outfits/{code}/like"))
            .add_header(cookie(), HeaderValue::from_static("dfl_session=gone"))
            .await;
        assert_eq!(stale.status_code(), 401);

        let unknown = request.get("/api/outfits/AAAAAAAA/social").await;
        assert_eq!(unknown.status_code(), 404);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn a_like_is_idempotent_and_counted() {
    request::<App, _, _>(|request, ctx| async move {
        let owner = sign_in(&ctx, "4611686021", "Owner#1").await;
        let first = sign_in(&ctx, "4611686022", "First#1").await;
        let second = sign_in(&ctx, "4611686023", "Second#1").await;
        let (_id, code) = outfit_of(&ctx, owner.id, "Frost", true).await;

        let liked = social(&like(&request, &first, &code, true).await);
        assert_eq!((liked.likes, liked.liked), (1, true));
        // Liking twice is one like.
        let again = social(&like(&request, &first, &code, true).await);
        assert_eq!((again.likes, again.liked), (1, true));
        // Everyone else sees the count, not the like.
        let anonymous = social(&get_social(&request, &code).await);
        assert_eq!((anonymous.likes, anonymous.liked), (1, false));
        let other = social(&rpc_social(&request, Some(&second), &code).await);
        assert_eq!((other.likes, other.liked), (1, false));

        let two = social(&like(&request, &second, &code, true).await);
        assert_eq!((two.likes, two.liked), (2, true));

        let unliked = social(&like(&request, &first, &code, false).await);
        assert_eq!((unliked.likes, unliked.liked), (1, false));
        // Unliking twice is still one fewer.
        let unliked = social(&like(&request, &first, &code, false).await);
        assert_eq!((unliked.likes, unliked.liked), (1, false));
        assert_eq!(social(&get_social(&request, &code).await).likes, 1);

        // The function likes too, and answers the same as the route read.
        let by_rpc = request
            .post("/rpc/set_liked")
            .add_header(cookie(), first.cookie.clone())
            .json(&json!({ "code": code, "liked": true }))
            .await;
        assert_eq!(by_rpc.status_code(), 200, "{}", by_rpc.text());
        assert_eq!(
            social(&by_rpc.json()).likes,
            social(&get_social(&request, &code).await).likes
        );
    })
    .await;
}

#[tokio::test]
#[serial]
async fn comments_are_trimmed_checked_and_newest_first() {
    request::<App, _, _>(|request, ctx| async move {
        let owner = sign_in(&ctx, "4611686021", "Owner#1").await;
        let author = sign_in(&ctx, "4611686022", "Commenter#1").await;
        let (_id, code) = outfit_of(&ctx, owner.id, "Frost", true).await;

        let created = comment(&request, &author, &code, "  first  ").await;
        assert_eq!(created.status_code(), 200, "{}", created.text());
        let first = created.json::<Value>();
        assert_eq!(first["body"], "first");
        assert_eq!(first["author"], "Commenter#1");
        assert_eq!(first["author_id"], author.id);
        assert_eq!(first["mine"], true);
        assert!(
            first["created_at"]
                .as_str()
                .is_some_and(|at| at.contains('T')),
            "{first}"
        );
        let second = comment(&request, &owner, &code, "second").await;
        assert_eq!(second.status_code(), 200, "{}", second.text());

        let as_author = social(&rpc_social(&request, Some(&author), &code).await);
        assert_eq!(as_author.comment_count, 2);
        let bodies: Vec<&str> = as_author
            .comments
            .iter()
            .map(|comment| comment.body.as_str())
            .collect();
        assert_eq!(bodies, ["second", "first"]);
        assert!(!as_author.comments[0].mine);
        assert!(as_author.comments[1].mine);
        assert_eq!(as_author.comments[1].author, "Commenter#1");
        // The owner sees the same comments, not as their own.
        let as_owner = social(&rpc_social(&request, Some(&owner), &code).await);
        assert!(as_owner.comments[0].mine);
        assert!(!as_owner.comments[1].mine);

        // Empty, too long, or holding a word of the lists: refused, with a
        // description the client can show.
        let too_long = "a".repeat(501);
        for body in ["   ".to_owned(), too_long, a_banned_word()] {
            let response = comment(&request, &author, &code, &body).await;
            // No body in the message: it may hold the sample from the lists.
            assert_eq!(response.status_code(), 400);
            let refusal = response.json::<ErrorBody>();
            assert_eq!(refusal.error, ErrorCode::BadRequest);
            assert!(
                refusal
                    .description
                    .as_ref()
                    .is_some_and(|text| !text.is_empty()),
                "{refusal:?}"
            );
        }
        let unknown = comment(&request, &author, "AAAAAAAA", "hello").await;
        assert_eq!(unknown.status_code(), 404);

        // The function writes what the route reads.
        let by_rpc = request
            .post("/rpc/add_comment")
            .add_header(cookie(), author.cookie.clone())
            .json(&json!({ "code": code, "body": "  through the function  " }))
            .await;
        assert_eq!(by_rpc.status_code(), 200, "{}", by_rpc.text());
        let written = social(&get_social(&request, &code).await);
        assert_eq!(written.comment_count, 3);
        assert_eq!(written.comments[0].body, "through the function");
        assert!(!written.comments[0].mine);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn comments_are_rate_limited() {
    request::<App, _, _>(|request, ctx| async move {
        let owner = sign_in(&ctx, "4611686021", "Owner#1").await;
        let author = sign_in(&ctx, "4611686022", "Commenter#1").await;
        let (_id, code) = outfit_of(&ctx, owner.id, "Frost", true).await;

        // The test settings allow a burst of twelve, then one every hour.
        for index in 0..12 {
            let response = comment(&request, &author, &code, &format!("comment {index}")).await;
            assert_eq!(response.status_code(), 200, "{}", response.text());
        }
        let refused = comment(&request, &author, &code, "one too many").await;
        assert_eq!(refused.status_code(), 429, "{}", refused.text());
        assert_eq!(refusal_code(&refused), ErrorCode::RateLimited);
        assert!(refused.maybe_header("retry-after").is_some());
        assert_eq!(social(&get_social(&request, &code).await).comment_count, 12);

        // Another account has its own allowance.
        let other = sign_in(&ctx, "4611686023", "Other#1").await;
        let response = comment(&request, &other, &code, "mine").await;
        assert_eq!(response.status_code(), 200, "{}", response.text());
    })
    .await;
}

#[tokio::test]
#[serial]
async fn comments_are_deleted_by_their_author_or_the_creator() {
    request::<App, _, _>(|request, ctx| async move {
        let owner = sign_in(&ctx, "4611686021", "Owner#1").await;
        let author = sign_in(&ctx, "4611686022", "Commenter#1").await;
        let stranger = sign_in(&ctx, "4611686023", "Stranger#1").await;
        let (_id, code) = outfit_of(&ctx, owner.id, "Frost", true).await;

        let created = comment(&request, &author, &code, "first").await;
        let id = created.json::<Value>()["id"].as_i64().expect("id");
        let path = format!("/api/comments/{id}");

        let refused = request
            .delete(&path)
            .add_header(cookie(), stranger.cookie.clone())
            .await;
        assert_eq!(refused.status_code(), 403);
        assert_eq!(refusal_code(&refused), ErrorCode::Forbidden);
        assert_eq!(social(&get_social(&request, &code).await).comment_count, 1);

        // Its author may.
        let deleted = request
            .delete(&path)
            .add_header(cookie(), author.cookie.clone())
            .await;
        assert_eq!(deleted.status_code(), 204);
        let again = request
            .delete(&path)
            .add_header(cookie(), author.cookie.clone())
            .await;
        assert_eq!(again.status_code(), 204);
        assert_eq!(social(&get_social(&request, &code).await).comment_count, 0);

        // So may the outfit's creator, on somebody else's comment.
        let created = comment(&request, &author, &code, "second").await;
        let id = created.json::<Value>()["id"].as_i64().expect("id");
        let deleted = request
            .delete(&format!("/api/comments/{id}"))
            .add_header(cookie(), owner.cookie.clone())
            .await;
        assert_eq!(deleted.status_code(), 204);
        let gone = request
            .delete(&format!("/api/comments/{id}"))
            .add_header(cookie(), owner.cookie.clone())
            .await;
        assert_eq!(gone.status_code(), 204);

        // The function refuses and deletes alike.
        let created = comment(&request, &author, &code, "third").await;
        let id = created.json::<Value>()["id"].as_i64().expect("id");
        let refused = request
            .post("/rpc/delete_comment")
            .add_header(cookie(), stranger.cookie.clone())
            .json(&json!({ "id": id }))
            .await;
        assert_eq!(refused.status_code(), 403, "{}", refused.text());
        let deleted = request
            .post("/rpc/delete_comment")
            .add_header(cookie(), author.cookie.clone())
            .json(&json!({ "id": id }))
            .await;
        assert_eq!(deleted.status_code(), 200, "{}", deleted.text());
    })
    .await;
}

#[tokio::test]
#[serial]
async fn tags_are_normalized_deduped_limited_and_creator_only() {
    request::<App, _, _>(|request, ctx| async move {
        let creator = sign_in(&ctx, "4611686021", "Creator#1").await;
        let other = sign_in(&ctx, "4611686022", "Other#1").await;
        let (_id, code) = outfit_of(&ctx, creator.id, "Frost", true).await;

        let refused = tags(&request, &other, &code, &["void"]).await;
        assert_eq!(refused.status_code(), 403);
        assert_eq!(refusal_code(&refused), ErrorCode::Forbidden);

        let set = tags(
            &request,
            &creator,
            &code,
            &["Iron Banner", "iron-banner", "#Void  Walker", "void-walker"],
        )
        .await;
        assert_eq!(set.status_code(), 200, "{}", set.text());
        assert_eq!(set.json::<Vec<String>>(), ["iron-banner", "void-walker"]);
        assert_eq!(
            social(&get_social(&request, &code).await).tags,
            ["iron-banner", "void-walker"]
        );
        assert!(social(&rpc_social(&request, Some(&creator), &code).await).can_edit_tags);
        assert!(!social(&rpc_social(&request, Some(&other), &code).await).can_edit_tags);

        // The function replaces the whole list, as the route does.
        let by_rpc = request
            .post("/rpc/set_tags")
            .add_header(cookie(), creator.cookie.clone())
            .json(&json!({ "code": code, "tags": ["Raid Night", "raid  night"] }))
            .await;
        assert_eq!(by_rpc.status_code(), 200, "{}", by_rpc.text());
        assert_eq!(by_rpc.json::<Vec<String>>(), ["raid-night"]);
        assert_eq!(
            social(&get_social(&request, &code).await).tags,
            ["raid-night"]
        );

        let nine = (0..9).map(|n| format!("tag{n}")).collect::<Vec<_>>();
        let nine = nine.iter().map(String::as_str).collect::<Vec<_>>();
        let too_many = tags(&request, &creator, &code, &nine).await;
        assert_eq!(too_many.status_code(), 400, "{}", too_many.text());
        assert_eq!(refusal_code(&too_many), ErrorCode::BadRequest);

        let too_short = tags(&request, &creator, &code, &["a"]).await;
        assert_eq!(too_short.status_code(), 400);
        let description = too_short
            .json::<ErrorBody>()
            .description
            .expect("a description");
        assert!(description.contains("2 characters"), "{description}");

        let banned = a_banned_word();
        let refused = tags(&request, &creator, &code, &[banned.as_str()]).await;
        assert_eq!(refused.status_code(), 400);
        let description = refused
            .json::<ErrorBody>()
            .description
            .expect("a description");
        assert!(!description.is_empty());
        // None of the refusals changed what is stored.
        assert_eq!(
            social(&get_social(&request, &code).await).tags,
            ["raid-night"]
        );

        let unknown = tags(&request, &creator, "AAAAAAAA", &["void"]).await;
        assert_eq!(unknown.status_code(), 404);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn the_gallery_filters_by_tag() {
    request::<App, _, _>(|request, ctx| async move {
        let creator = sign_in(&ctx, "4611686021", "Creator#1").await;
        let (_first, first) = outfit_of(&ctx, creator.id, "First", true).await;
        let (_second, second) = outfit_of(&ctx, creator.id, "Second", true).await;
        let (_other, other) = outfit_of(&ctx, creator.id, "Other", true).await;
        let (_bare, bare) = outfit_of(&ctx, creator.id, "Bare", true).await;
        for (code, tag) in [
            (&first, "Iron Banner"),
            (&second, "iron-banner"),
            (&other, "Void"),
        ] {
            let set = tags(&request, &creator, code, &[tag]).await;
            assert_eq!(set.status_code(), 200, "{}", set.text());
        }

        let listed = request.get("/api/outfits?tag=iron-banner").await;
        assert_eq!(listed.status_code(), 200, "{}", listed.text());
        let listed: Value = listed.json();
        let mut codes: Vec<&str> = listed["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|item| item["code"].as_str().expect("code"))
            .collect();
        codes.sort_unstable();
        let mut expected = [first.as_str(), second.as_str()];
        expected.sort_unstable();
        assert_eq!(codes, expected);
        assert_eq!(listed["total_items"], 2);

        // A tag written as people do is read like one.
        let spaced: Value = request.get("/api/outfits?tag=Iron%20Banner").await.json();
        assert_eq!(spaced["total_items"], 2);
        assert!(!codes.contains(&bare.as_str()));
        assert!(!codes.contains(&other.as_str()));

        // The function's gallery query filters alike.
        let query = serde_qs::to_string(&json!({ "query": {
            "sort": "recent", "page": 1, "tag": "iron-banner",
        } }))
        .expect("query");
        let by_rpc = request.get(&format!("/rpc/gallery?{query}")).await;
        assert_eq!(by_rpc.status_code(), 200, "{}", by_rpc.text());
        let by_rpc: Value = by_rpc.json();
        let mut rpc_codes: Vec<&str> = by_rpc["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|item| item["code"].as_str().expect("code"))
            .collect();
        rpc_codes.sort_unstable();
        assert_eq!(rpc_codes, expected);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn deleting_an_outfit_removes_its_social_rows() {
    request::<App, _, _>(|request, ctx| async move {
        let creator = sign_in(&ctx, "4611686021", "Creator#1").await;
        let fan = sign_in(&ctx, "4611686022", "Fan#1").await;
        let (id, code) = outfit_of(&ctx, creator.id, "Frost", true).await;
        assert_eq!(like(&request, &fan, &code, true).await["likes"], 1);
        assert_eq!(
            comment(&request, &fan, &code, "nice").await.status_code(),
            200
        );
        assert_eq!(
            tags(&request, &creator, &code, &["void"])
                .await
                .status_code(),
            200
        );

        let deleted = request
            .delete(&format!("/api/outfits/{code}"))
            .add_header(cookie(), creator.cookie.clone())
            .await;
        assert_eq!(deleted.status_code(), 204, "{}", deleted.text());

        for count in [
            entities::outfit_likes::Entity::find()
                .filter(entities::outfit_likes::Column::OutfitId.eq(id))
                .count(&ctx.db)
                .await
                .expect("likes"),
            entities::outfit_comments::Entity::find()
                .filter(entities::outfit_comments::Column::OutfitId.eq(id))
                .count(&ctx.db)
                .await
                .expect("comments"),
            entities::outfit_tags::Entity::find()
                .filter(entities::outfit_tags::Column::OutfitId.eq(id))
                .count(&ctx.db)
                .await
                .expect("tags"),
        ] {
            assert_eq!(count, 0);
        }
        assert_eq!(
            request
                .get(&format!("/api/outfits/{code}/social"))
                .await
                .status_code(),
            404
        );
    })
    .await;
}
