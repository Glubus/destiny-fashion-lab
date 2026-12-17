//! Previews, gallery, view counts, CORS and the public pages.

use axum::http::{HeaderName, HeaderValue};
use base64::{Engine, engine::general_purpose::STANDARD};
use loco_rs::{TestServer, app::AppContext, testing::prelude::*};
use sea_orm::{EntityTrait, PaginatorTrait};
use serde_json::{Value, json};
use serial_test::serial;
use server::app::App;
use wardrobe::outfits;

use super::saved::{Visitor, cookie, create_as, legacy_outfit, sign_in};
use crate::fixtures::{SHADER, TITAN_HELMET, WEAPON, seed_catalog, webp};

fn outfit(name: &str, class: &str, listed: bool) -> Value {
    json!({
        "name": name,
        "listed": listed,
        "payload": { "v": 1, "class": class, "body": "male", "slots": {} },
    })
}

fn with_image(mut body: Value, image: &[u8]) -> Value {
    body["image"] = json!(STANDARD.encode(image));
    body
}

/// The account that makes the outfits of a test.
async fn author(ctx: &AppContext) -> Visitor {
    sign_in(ctx, "4611686018", "Osef#1234").await
}

/// Opens the page of an outfit as `visitor`, a signed-out visitor when `None`.
async fn open(request: &TestServer, visitor: Option<&Visitor>, code: &str) {
    let mut page = request.get(&format!("/o/{code}"));
    if let Some(visitor) = visitor {
        page = page.add_header(cookie(), visitor.cookie.clone());
    }
    page.await.assert_status_ok();
}

async fn views(request: &TestServer, code: &str) -> i64 {
    request
        .get(&format!("/api/outfits/{code}"))
        .await
        .json::<Value>()["views"]
        .as_i64()
        .expect("views")
}

fn origin() -> (HeaderName, HeaderValue) {
    (
        HeaderName::from_static("origin"),
        HeaderValue::from_static("https://example.org"),
    )
}

#[tokio::test]
#[serial]
async fn stores_and_serves_the_preview_image() {
    request::<App, _, _>(|request, ctx| async move {
        let image = webp(1200, 630, 1000);
        let code = create_as(
            &request,
            &author(&ctx).await,
            &with_image(outfit("Frost", "titan", false), &image),
        )
        .await;

        let served = request.get(&format!("/api/outfits/{code}/image")).await;
        served.assert_status_ok();
        assert_eq!(served.header("content-type"), "image/webp");
        assert!(
            served
                .header("cache-control")
                .to_str()
                .expect("ascii")
                .contains("max-age=31536000")
        );
        assert_eq!(served.as_bytes().as_ref(), image.as_slice());

        let read: Value = request.get(&format!("/api/outfits/{code}")).await.json();
        assert_eq!(read["image"], format!("/api/outfits/{code}/image"));
    })
    .await;
}

#[tokio::test]
#[serial]
async fn outfits_without_an_image_have_none_to_serve() {
    request::<App, _, _>(|request, ctx| async move {
        let code = create_as(
            &request,
            &author(&ctx).await,
            &outfit("Plain", "titan", false),
        )
        .await;
        let read: Value = request.get(&format!("/api/outfits/{code}")).await.json();
        assert_eq!(read["image"], Value::Null);
        let served = request.get(&format!("/api/outfits/{code}/image")).await;
        assert_eq!(served.status_code(), 404);
        let unknown = request.get("/api/outfits/AAAAAAAA/image").await;
        assert_eq!(unknown.status_code(), 404);
    })
    .await;
}

/// Posts each image with an outfit: every one is refused with an `image`
/// error and nothing is saved. At most 12 per test: `test.yaml` lets 12
/// creations through at once.
async fn assert_refused(request: &TestServer, ctx: &AppContext, images: [(&str, Value); 3]) {
    let visitor = author(ctx).await;
    for (reason, image) in images {
        let mut body = outfit("Frost", "titan", true);
        body["image"] = image;
        let response = request
            .post("/api/outfits")
            .add_header(cookie(), visitor.cookie.clone())
            .json(&body)
            .await;
        assert_eq!(response.status_code(), 422, "{reason}");
        let errors = &response.json::<Value>()["errors"];
        assert!(errors["image"].is_string(), "{reason}: {errors}");
    }
    let saved = outfits::Entity::find().count(&ctx.db).await.expect("count");
    assert_eq!(saved, 0);
}

#[tokio::test]
#[serial]
async fn refuses_unacceptable_images_and_stores_nothing() {
    request::<App, _, _>(|request, ctx| async move {
        let images = [
            ("not base64", json!("***")),
            ("size", json!(STANDARD.encode(webp(1200, 629, 0)))),
            (
                "weight",
                json!(STANDARD.encode(webp(1200, 630, 600 * 1024))),
            ),
        ];
        assert_refused(&request, &ctx, images).await;
    })
    .await;
}

#[tokio::test]
#[serial]
async fn refuses_previews_that_are_no_complete_webp() {
    request::<App, _, _>(|request, ctx| async move {
        let png = [
            &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..],
            &[0; 64],
        ]
        .concat();
        let whole = webp(1200, 630, 100);
        let images = [
            ("png", json!(STANDARD.encode(png))),
            (
                "jpeg",
                json!(STANDARD.encode([0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, 0xFF, 0xD9])),
            ),
            ("cut", json!(STANDARD.encode(&whole[..whole.len() - 10]))),
        ];
        assert_refused(&request, &ctx, images).await;
    })
    .await;
}

#[tokio::test]
#[serial]
async fn lists_only_listed_outfits() {
    request::<App, _, _>(|request, ctx| async move {
        let author = author(&ctx).await;
        let older = create_as(&request, &author, &outfit("Older", "titan", true)).await;
        create_as(&request, &author, &outfit("Private", "titan", false)).await;
        let hunter = create_as(&request, &author, &outfit("Hood", "hunter", true)).await;
        let newer = create_as(&request, &author, &outfit("Newer", "titan", true)).await;

        let all: Value = request.get("/api/outfits").await.json();
        let codes: Vec<&str> = all["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|item| item["code"].as_str().expect("code"))
            .collect();
        assert_eq!(codes, [newer.as_str(), hunter.as_str(), older.as_str()]);
        assert_eq!(all["total_items"], 3);
        let first = &all["items"][0];
        assert_eq!(first["name"], "Newer");
        assert_eq!(first["class"], "titan");
        assert_eq!(first["body"], "male");
        assert_eq!(first["views"], 0);
        assert_eq!(first["image"], Value::Null);
        assert!(first.get("payload").is_none());

        let hunters: Value = request.get("/api/outfits?class=hunter").await.json();
        assert_eq!(hunters["total_items"], 1);
        assert_eq!(hunters["items"][0]["code"], hunter.as_str());

        let second_page: Value = request.get("/api/outfits?page=2&page_size=2").await.json();
        assert_eq!(second_page["total_pages"], 2);
        assert_eq!(second_page["items"][0]["code"], older.as_str());

        let capped: Value = request.get("/api/outfits?page_size=500").await.json();
        assert_eq!(capped["page_size"], 50);

        let wrong_sort = request.get("/api/outfits?sort=loudest").await;
        assert_eq!(wrong_sort.status_code(), 400);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn summaries_show_what_the_outfit_wears_with_catalog_hashes() {
    request::<App, _, _>(|request, ctx| async move {
        seed_catalog(&ctx.db).await;
        let body = json!({
            "name": "Plain",
            "listed": true,
            "payload": {
                "v": 1, "class": "titan", "body": "male",
                "slots": { "helmet": { "item": TITAN_HELMET, "shader": SHADER } },
                "weapon": { "item": WEAPON },
            },
        });
        let author = author(&ctx).await;
        create_as(&request, &author, &body).await;
        create_as(&request, &author, &outfit("Bare", "titan", true)).await;

        let all: Value = request.get("/api/outfits").await.json();
        assert_eq!(all["items"][0]["name"], "Bare");
        assert_eq!(all["items"][0]["look"], json!([]));
        assert_eq!(
            all["items"][1]["look"],
            json!([
                {
                    "slot": "helmet", "hash": TITAN_HELMET, "name": "Iron Will Helm",
                    "icon": format!("/icons/{TITAN_HELMET}.jpg"),
                    "shader": {
                        "hash": SHADER, "name": "Iron Battalion",
                        "icon": format!("/icons/{SHADER}.jpg"),
                    },
                },
                // A card is about the armor: no weapon, even a saved one.
            ])
        );
    })
    .await;
}

#[tokio::test]
#[serial]
async fn outfits_show_their_author_and_older_anonymous_ones_stay_readable() {
    request::<App, _, _>(|request, ctx| async move {
        let author = author(&ctx).await;
        let mine = create_as(&request, &author, &outfit("Mine", "titan", true)).await;
        // Saved before sign-in was required: no author, still read and shown.
        let anonymous = legacy_outfit(&ctx, "Nobody's", true).await;

        let listed: Value = request.get("/api/outfits").await.json();
        assert_eq!(listed["items"][0]["code"], anonymous.as_str());
        assert_eq!(listed["items"][0]["author"], Value::Null);
        assert_eq!(listed["items"][1]["author"], "Osef#1234");
        let shown: Value = request.get(&format!("/api/outfits/{mine}")).await.json();
        assert_eq!(shown["author"], "Osef#1234");
        let old: Value = request
            .get(&format!("/api/outfits/{anonymous}"))
            .await
            .json();
        assert_eq!(old["name"], "Nobody's");
        assert_eq!(old["author"], Value::Null);
        let page = request.get(&format!("/o/{anonymous}")).await.text();
        assert!(
            page.contains("Nobody&#x27;s") || page.contains("Nobody's"),
            "{page}"
        );
    })
    .await;
}

#[tokio::test]
#[serial]
async fn popular_sorts_by_views() {
    request::<App, _, _>(|request, ctx| async move {
        let author = author(&ctx).await;
        let quiet = create_as(&request, &author, &outfit("Quiet", "titan", true)).await;
        let loud = create_as(&request, &author, &outfit("Loud", "titan", true)).await;
        let newest = create_as(&request, &author, &outfit("Newest", "titan", true)).await;
        // Two visitors, one view each.
        let fan = sign_in(&ctx, "4611686019", "Fan#1").await;
        for visitor in [&author, &fan] {
            open(&request, Some(visitor), &loud).await;
        }
        open(&request, Some(&fan), &quiet).await;

        let popular: Value = request.get("/api/outfits?sort=popular").await.json();
        let order: Vec<(&str, i64)> = popular["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|item| {
                (
                    item["code"].as_str().expect("code"),
                    item["views"].as_i64().expect("views"),
                )
            })
            .collect();
        assert_eq!(
            order,
            [
                (loud.as_str(), 2),
                (quiet.as_str(), 1),
                (newest.as_str(), 0)
            ]
        );
    })
    .await;
}

#[tokio::test]
#[serial]
async fn counts_server_rendered_views_only() {
    request::<App, _, _>(|request, ctx| async move {
        let author = author(&ctx).await;
        let code = create_as(&request, &author, &outfit("Seen", "titan", false)).await;
        assert_eq!(views(&request, &code).await, 0);

        open(&request, Some(&author), &code).await;
        assert_eq!(views(&request, &code).await, 1);
        let fan = sign_in(&ctx, "4611686019", "Fan#1").await;
        open(&request, Some(&fan), &code).await;
        assert_eq!(views(&request, &code).await, 2);

        // Reading through the API, or an unknown code, is no view.
        request.get(&format!("/api/outfits/{code}/image")).await;
        request.get("/o/nothere1").await;
        assert_eq!(views(&request, &code).await, 2);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn a_visitor_counts_one_view_per_outfit_so_looping_cannot_pump_popular() {
    request::<App, _, _>(|request, ctx| async move {
        let author = author(&ctx).await;
        let code = create_as(&request, &author, &outfit("Looped", "titan", true)).await;
        let other = create_as(&request, &author, &outfit("Other", "titan", true)).await;

        // Signed in: one view however often the page is opened.
        let fan = sign_in(&ctx, "4611686019", "Fan#1").await;
        for _ in 0..5 {
            open(&request, Some(&fan), &code).await;
        }
        assert_eq!(views(&request, &code).await, 1);
        // Another outfit is another view; another visitor is another view.
        open(&request, Some(&fan), &other).await;
        assert_eq!(views(&request, &other).await, 1);
        open(&request, Some(&author), &code).await;
        assert_eq!(views(&request, &code).await, 2);

        // Signed out: told apart by network, here all the same one. Made-up
        // cookies are no other visitors.
        for _ in 0..3 {
            open(&request, None, &code).await;
        }
        let made_up = request
            .get(&format!("/o/{code}"))
            .add_header(cookie(), HeaderValue::from_static("dfl_session=made-up"))
            .await;
        made_up.assert_status_ok();
        let forged = request
            .get(&format!("/o/{code}"))
            .add_header(
                cookie(),
                HeaderValue::from_static("dfl_session=other-made-up"),
            )
            .await;
        forged.assert_status_ok();
        assert_eq!(views(&request, &code).await, 3);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn preview_tags_name_the_image_only_when_there_is_one() {
    request::<App, _, _>(|request, ctx| async move {
        let author = author(&ctx).await;
        let with = create_as(
            &request,
            &author,
            &with_image(outfit("Framed", "titan", false), &webp(1200, 630, 0)),
        )
        .await;
        let without = create_as(&request, &author, &outfit("Bare", "titan", false)).await;

        let html = request.get(&format!("/o/{with}")).await.text();
        for tag in [
            format!(
                r#"<meta property="og:image" content="https://dfl.test/api/outfits/{with}/image""#
            ),
            r#"<meta property="og:image:width" content="1200""#.to_owned(),
            r#"<meta property="og:image:height" content="630""#.to_owned(),
            format!(r#"<meta property="og:url" content="https://dfl.test/o/{with}""#),
            r#"<meta property="og:type" content="website""#.to_owned(),
            r#"<meta name="twitter:card" content="summary_large_image""#.to_owned(),
        ] {
            assert!(html.contains(&tag), "{tag}\n{html}");
        }

        let html = request.get(&format!("/o/{without}")).await.text();
        assert!(!html.contains("og:image"), "{html}");
        assert!(
            html.contains(r#"<meta name="twitter:card" content="summary""#),
            "{html}"
        );
        assert!(
            html.contains(&format!(
                r#"<meta property="og:url" content="https://dfl.test/o/{without}""#
            )),
            "{html}"
        );
    })
    .await;
}

#[tokio::test]
#[serial]
async fn get_endpoints_allow_any_origin_but_posting_does_not() {
    request::<App, _, _>(|request, ctx| async move {
        seed_catalog(&ctx.db).await;
        let (name, value) = origin();
        let author = author(&ctx).await;
        let code = create_as(
            &request,
            &author,
            &with_image(outfit("Open", "titan", true), &webp(1200, 630, 0)),
        )
        .await;

        for path in [
            "/api/catalog".to_owned(),
            format!("/api/items/{TITAN_HELMET}"),
            "/api/outfits".to_owned(),
            format!("/api/outfits/{code}"),
            format!("/api/outfits/{code}/image"),
            "/api/openapi.json".to_owned(),
        ] {
            let response = request
                .get(&path)
                .add_header(name.clone(), value.clone())
                .await;
            response.assert_status_ok();
            assert_eq!(
                response.header("access-control-allow-origin"),
                "*",
                "{path}"
            );
        }

        let posted = request
            .post("/api/outfits")
            .add_header(name.clone(), value)
            .add_header(cookie(), author.cookie.clone())
            .json(&outfit("Cross", "titan", false))
            .await;
        // Another origin cannot create outfits (nor change anything else),
        // and gets no CORS headers to read the refusal with.
        assert_eq!(posted.status_code(), 403);
        assert!(
            posted
                .headers()
                .get("access-control-allow-origin")
                .is_none()
        );
        // From the site itself, the same request goes through.
        let own = request
            .post("/api/outfits")
            .add_header(name, HeaderValue::from_static("https://dfl.test"))
            .add_header(cookie(), author.cookie.clone())
            .json(&outfit("Own", "titan", false))
            .await;
        assert_eq!(own.status_code(), 201);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn the_gallery_page_shows_listed_outfits() {
    request::<App, _, _>(|request, ctx| async move {
        let author = author(&ctx).await;
        let code = create_as(&request, &author, &outfit("Shown off", "hunter", true)).await;
        create_as(&request, &author, &outfit("Kept private", "titan", false)).await;

        let page = request.get("/gallery").await;
        page.assert_status_ok();
        let html = page.text();
        assert!(html.contains("Shown off"), "{html}");
        assert!(html.contains("Male Hunter"), "{html}");
        assert!(html.contains(&format!(r#"href="/o/{code}""#)), "{html}");
        assert!(!html.contains("Kept private"), "{html}");
        assert!(html.contains(r#"href="/gallery?sort=popular""#), "{html}");
        assert!(html.contains(r#"href="/""#), "{html}");

        let filtered = request.get("/gallery?class=titan").await.text();
        assert!(!filtered.contains("Shown off"), "{filtered}");
        assert!(filtered.contains("No outfits here yet"), "{filtered}");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn the_api_page_is_scalar_reading_the_openapi_document() {
    request::<App, _, _>(|request, _ctx| async move {
        let page = request.get("/api").await;
        page.assert_status_ok();
        let html = page.text();
        for expected in ["@scalar/api-reference", "/api/openapi.json", r#"href="/""#] {
            assert!(html.contains(expected), "{expected}\n{html}");
        }
    })
    .await;
}

#[tokio::test]
#[serial]
async fn the_openapi_document_lists_the_public_api() {
    request::<App, _, _>(|request, _ctx| async move {
        let response = request.get("/api/openapi.json").await;
        response.assert_status_ok();
        let spec = response.json::<Value>();
        assert!(
            spec["openapi"]
                .as_str()
                .is_some_and(|v| v.starts_with("3."))
        );
        assert_eq!(spec["servers"][0]["url"], "https://dfl.test");

        let paths = spec["paths"].as_object().expect("paths");
        for (path, methods) in [
            ("/api/catalog", vec!["get"]),
            ("/api/items/{hash}", vec!["get"]),
            ("/api/manifest", vec!["get"]),
            ("/api/outfits", vec!["get", "post"]),
            ("/api/outfits/{code}", vec!["get"]),
            ("/api/outfits/{code}/image", vec!["get"]),
            ("/api/outfits/{code}/dim", vec!["get"]),
        ] {
            let operations = paths
                .get(path)
                .unwrap_or_else(|| panic!("{path} is missing"));
            for method in methods {
                assert!(operations.get(method).is_some(), "{method} {path}");
            }
        }
        // Seven documents: the gallery, one outfit (read and delete share
        // its path), its image and DIM link, the three catalog reads. The
        // account and social routes are not in it.
        assert_eq!(
            paths.len(),
            7,
            "only the public API is documented: {paths:?}"
        );

        let create = &paths["/api/outfits"]["post"];
        for status in ["401", "422", "429"] {
            assert!(
                create["responses"].get(status).is_some(),
                "{status}: {create}"
            );
        }
        let image = &paths["/api/outfits/{code}/image"]["get"]["responses"]["200"];
        assert!(image["content"].get("image/webp").is_some(), "{image}");

        let schemas = &spec["components"]["schemas"];
        for name in ["NewOutfit", "Payload", "OutfitResponse", "ErrorBody"] {
            assert!(schemas.get(name).is_some(), "schema {name} is missing");
        }
        let new_outfit = &schemas["NewOutfit"]["properties"];
        for field in ["name", "payload", "listed", "image"] {
            assert!(new_outfit.get(field).is_some(), "NewOutfit.{field}");
        }
        let payload = &schemas["Payload"]["properties"];
        for field in ["weapon", "pose", "animation"] {
            assert!(payload.get(field).is_some(), "Payload.{field}");
        }
        assert!(schemas["OutfitSummary"]["properties"]["look"].is_object());
        for schema in ["OutfitSummary", "OutfitResponse"] {
            for field in ["author", "author_id"] {
                let property = &schemas[schema]["properties"][field];
                assert!(property.is_object(), "{schema}.{field}");
            }
        }
        let list = &paths["/api/outfits"]["get"]["parameters"];
        let filters: Vec<&str> = list
            .as_array()
            .expect("parameters")
            .iter()
            .filter_map(|parameter| parameter["name"].as_str())
            .collect();
        for filter in ["author", "class", "sort", "tag", "page", "page_size"] {
            assert!(filters.contains(&filter), "?{filter} in {filters:?}");
        }
    })
    .await;
}
