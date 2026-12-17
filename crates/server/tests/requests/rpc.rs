//! The server functions at `/rpc/<name>` against the REST routes they twin:
//! the same data, the same refusals, one shared budget of creations.

use std::{io::Read as _, net::SocketAddr, sync::atomic::Ordering, time::Duration};

use axum::http::{HeaderName, HeaderValue};
use axum_test::TestResponse;
use base64::{Engine, engine::general_purpose::STANDARD};
use dfl_types::{
    catalog::{CatalogPage, ItemResponse},
    error::{ErrorBody, ErrorCode},
    gallery::GalleryPage,
    my_outfits::MyOutfitsPage,
    outfit::SharedOutfit,
};
use futures_util::StreamExt as _;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use serial_test::serial;
use server_fns::FnError;
use wardrobe::outfits::IMAGE_MAX_BYTES;

use super::{
    bungie::{
        FEMALE_TITAN, MALE_HUNTER, Site, first_change_sent, owning_site, sign_in, site, wear_lines,
        wear_payload, wear_url,
    },
    saved::{create_as, legacy_outfit, sign_in as account},
};
use crate::fixtures::{
    SHADER, SHARED_HELMET_ORNAMENT, TITAN_ARMS, TITAN_ARMS_ORNAMENT, TITAN_EXOTIC_HELMET,
    TITAN_EXOTIC_HELMET_ORNAMENT, TITAN_HELMET, animating, seed_catalog, seed_default_outfit, webp,
};

/// `GET /rpc/<name>` with `args` in the query as the browser writes them.
async fn read(site: &Site, name: &str, args: &Value) -> TestResponse {
    let query = serde_qs::to_string(args).expect("arguments encode");
    site.server.get(&format!("/rpc/{name}?{query}")).await
}

/// `POST /rpc/<name>` with `args` as the JSON body.
async fn write(site: &Site, name: &str, args: &Value) -> TestResponse {
    site.server.post(&format!("/rpc/{name}")).json(args).await
}

/// The status and code of a refusal by a function, which carries both in
/// its body as well as in its HTTP status.
fn refused(response: &TestResponse) -> (u16, ErrorCode) {
    let status = response.status_code().as_u16();
    match response.json::<FnError>() {
        FnError::Api {
            status: told, body, ..
        } => {
            assert_eq!(told, status, "{}", response.text());
            (status, body.error)
        }
        other => panic!("{status}: {other:?}"),
    }
}

/// The status and code of a REST refusal.
fn refused_by_rest(response: &TestResponse) -> (u16, ErrorCode) {
    (
        response.status_code().as_u16(),
        response.json::<ErrorBody>().error,
    )
}

pub(super) fn outfit_body(name: &str) -> Value {
    json!({
        "name": name,
        "listed": true,
        "payload": {
            "v": 1, "class": "titan", "body": "female",
            "slots": {
                "helmet": {
                    "item": TITAN_EXOTIC_HELMET,
                    "ornament": TITAN_EXOTIC_HELMET_ORNAMENT,
                    "shader": SHADER,
                },
                "arms": { "item": TITAN_ARMS, "ornament": TITAN_ARMS_ORNAMENT },
            },
        },
    })
}

/// A save the catalog refuses: no name.
pub(super) fn nameless_body() -> Value {
    let mut body = outfit_body("  ");
    body["payload"]["slots"] = json!({});
    body
}

async fn rest_save(site: &Site, body: &Value) -> TestResponse {
    site.server.post("/api/outfits").json(body).await
}

async fn rpc_save(site: &Site, body: &Value) -> TestResponse {
    write(site, "save_outfit", &json!({ "outfit": body })).await
}

/// Both doors answer a read with the same JSON, once read as `T`.
async fn same_answer<T>(site: &Site, name: &str, args: &Value, rest: &str) -> T
where
    T: DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let by_rest = site.server.get(rest).await;
    assert_eq!(by_rest.status_code(), 200, "{rest}: {}", by_rest.text());
    let by_rpc = read(site, name, args).await;
    assert_eq!(by_rpc.status_code(), 200, "{name}: {}", by_rpc.text());
    let (by_rest, by_rpc) = (by_rest.json::<T>(), by_rpc.json::<T>());
    assert_eq!(by_rpc, by_rest, "{name}");
    by_rpc
}

#[tokio::test]
#[serial]
async fn every_read_gives_what_its_rest_route_gives() {
    let site = owning_site().await;
    // The shader's dye (see `fixtures::entry`) is animated, and red.
    site.ctx
        .shared_store
        .insert(std::sync::Arc::new(animating(&[SHADER + 10_000])));
    let palette = dfl_types::catalog::DyePalette {
        plate: ["#c81414".to_owned(), "#0f0f0f".to_owned()],
        cloth: ["#0f0f0f".to_owned(), "#c81414".to_owned()],
        suit: ["#c81414".to_owned(), "#0f0f0f".to_owned()],
    };
    <catalog::items::Model as catalog::items::ModelExt>::set_colors(
        &site.ctx.db,
        &[(
            SHADER,
            catalog::items::ShaderColors {
                colors: vec![
                    dfl_types::catalog::ShaderColor::Red,
                    dfl_types::catalog::ShaderColor::Black,
                ],
                palette: Some(palette.clone()),
            },
        )],
    )
    .await
    .expect("color set");
    let created = rest_save(&site, &outfit_body("Frost")).await;
    assert_eq!(created.status_code(), 201, "{}", created.text());
    let code = created.json::<Value>()["code"]
        .as_str()
        .expect("code")
        .to_owned();
    let saved = site.server.put(&format!("/api/me/saved/{code}")).await;
    assert_eq!(saved.status_code(), 204, "{}", saved.text());

    let gallery: GalleryPage = same_answer(
        &site,
        "gallery",
        &json!({ "query": { "sort": "recent", "page": 1 } }),
        "/api/outfits?sort=recent&page=1&page_size=12",
    )
    .await;
    assert_eq!(gallery.total_items, 1);
    assert_eq!(gallery.items[0].code, code);

    let catalog: CatalogPage = same_answer(
        &site,
        "catalog",
        &json!({ "query": {
            "kind": "armor", "class": "titan", "slot": "helmet",
            "text": "", "page": 1, "owned": false,
        } }),
        "/api/catalog?kind=armor&class=titan&slot=helmet&page=1&page_size=48",
    )
    .await;
    assert!(catalog.total_items >= 2, "{catalog:?}");
    let owned: CatalogPage = same_answer(
        &site,
        "catalog",
        &json!({ "query": {
            "kind": "armor", "class": "titan", "slot": "helmet",
            "text": "", "page": 1, "owned": true,
        } }),
        "/api/catalog?kind=armor&class=titan&slot=helmet&page=1&page_size=48&owned=true",
    )
    .await;
    assert!(owned.total_items < catalog.total_items, "{owned:?}");
    let searched: CatalogPage = same_answer(
        &site,
        "catalog",
        &json!({ "query": {
            "kind": "armor", "class": "titan", "slot": "helmet",
            "text": " Retinue ", "page": 1, "owned": false,
        } }),
        "/api/catalog?kind=armor&class=titan&slot=helmet&page=1&page_size=48&q=Retinue",
    )
    .await;
    assert!(searched.total_items < catalog.total_items, "{searched:?}");
    let shaders: CatalogPage = same_answer(
        &site,
        "catalog",
        &json!({ "query": {
            "kind": "shader", "class": "hunter", "slot": "arms",
            "text": "", "page": 1, "owned": false,
        } }),
        "/api/catalog?kind=shader&page=1&page_size=48",
    )
    .await;
    assert_eq!(shaders.total_items, 1);
    assert_eq!(shaders.items[0].palette, Some(palette));
    for (filters, rest, total) in [
        (json!({ "effect": true }), "effect=true", 1),
        (json!({ "colors": ["red"] }), "colors=red", 1),
        (json!({ "colors": ["blue"] }), "colors=blue", 0),
        (json!({ "colors": ["red", "black"] }), "colors=red,black", 1),
        (
            json!({ "colors": ["black", "blue"] }),
            "colors=black,blue",
            0,
        ),
        (json!({ "exotic": false }), "exotic=false", 1),
        (json!({ "exotic": true }), "exotic=true", 0),
        (
            json!({ "effect": true, "colors": ["blue"] }),
            "effect=true&colors=blue",
            0,
        ),
    ] {
        let mut query = json!({
            "kind": "shader", "class": "hunter", "slot": "arms",
            "text": "", "page": 1, "owned": false,
        });
        query
            .as_object_mut()
            .expect("an object")
            .extend(filters.as_object().expect("an object").clone());
        let page: CatalogPage = same_answer(
            &site,
            "catalog",
            &json!({ "query": query }),
            &format!("/api/catalog?kind=shader&page=1&page_size=48&{rest}"),
        )
        .await;
        assert_eq!(page.total_items, total, "{rest}");
    }

    let item: ItemResponse = same_answer(
        &site,
        "item",
        &json!({ "hash": TITAN_HELMET }),
        &format!("/api/items/{TITAN_HELMET}"),
    )
    .await;
    assert_eq!(item.hash, i64::from(TITAN_HELMET));

    let shared: SharedOutfit = same_answer(
        &site,
        "outfit",
        &json!({ "code": code }),
        &format!("/api/outfits/{code}"),
    )
    .await;
    assert_eq!(shared.name, "Frost");

    let saved: GalleryPage = same_answer(
        &site,
        "saved_page",
        &json!({ "page": 1 }),
        "/api/me/saved?page=1&page_size=12",
    )
    .await;
    assert_eq!(saved.items[0].code, code);
    let mine: MyOutfitsPage = same_answer(
        &site,
        "my_outfits_page",
        &json!({ "page": 1 }),
        "/api/me/outfits?page=1&page_size=12",
    )
    .await;
    assert_eq!(mine.items[0].entry.code, code);
    let codes: Vec<String> =
        same_answer(&site, "saved_codes", &json!({}), "/api/me/saved-codes").await;
    assert_eq!(codes, std::slice::from_ref(&code));
    let codes: Vec<String> =
        same_answer(&site, "my_outfit_codes", &json!({}), "/api/me/outfit-codes").await;
    assert_eq!(codes, [code]);

    let me: Value = same_answer(&site, "me", &json!({}), "/api/me").await;
    assert_eq!(me["signed_in"], true);
    let inventory: Value = same_answer(&site, "owned", &json!({}), "/api/me/owned").await;
    assert_eq!(inventory["status"], "ready");
    let imported: Value = same_answer(
        &site,
        "character_outfit",
        &json!({ "id": FEMALE_TITAN }),
        &format!("/api/me/characters/{FEMALE_TITAN}/outfit"),
    )
    .await;
    assert_eq!(imported["payload"]["class"], "titan");
    let overview: Value =
        same_answer(&site, "loadouts_overview", &json!({}), "/api/me/loadouts").await;
    assert_eq!(overview["characters"].as_array().map(Vec::len), Some(2));
}

/// What the editor asks for first: the name and icon of each piece it shows
/// in an empty slot, for every class, and of its weapon. The answer is the
/// catalog's and nothing else's: a server with no Bungie credentials gives
/// it, calls Bungie for none of it, and both doors say the same.
#[tokio::test]
#[serial]
async fn the_editors_default_pieces_are_named_from_the_catalog_without_bungie() {
    use dfl_types::outfit::{Class, DEFAULT_WEAPON, Slot};

    let site = site(false).await;
    seed_default_outfit(&site.ctx.db).await;
    let hashes: Vec<u32> = Class::ALL
        .into_iter()
        .flat_map(|class| Slot::ALL.map(|slot| class.default_armor(slot)))
        .chain([DEFAULT_WEAPON])
        .collect();
    assert_eq!(hashes.len(), 16);

    for hash in hashes {
        let by_rpc = read(&site, "item", &json!({ "hash": hash })).await;
        assert_eq!(by_rpc.status_code(), 200, "{hash}: {}", by_rpc.text());
        let item: ItemResponse = by_rpc.json();
        let label = item.label();
        assert!(label.name.starts_with("Default "), "{hash}: {label:?}");
        assert_eq!(label.icon, Some(format!("/icons/{hash}.jpg")), "{hash}");
        assert!(
            item.asset["gear"].is_array(),
            "{hash}: what the viewer loads"
        );
        assert!(!item.dye_channels().is_empty(), "{hash}");

        let by_rest = site.server.get(&format!("/api/items/{hash}")).await;
        assert_eq!(by_rest.json::<ItemResponse>(), item, "{hash}");
    }
    assert!(
        site.fake.calls.lock().expect("calls").is_empty(),
        "an item is read from the catalog, not from Bungie"
    );
}

/// What the random look draws among: every shader, and the ornaments of the
/// class and the shared ones, with the exotic and other classes' left out.
#[tokio::test]
#[serial]
async fn the_dice_pool_holds_the_shaders_and_the_non_exotic_ornaments_of_a_class() {
    use dfl_types::{catalog::RandomPool, outfit::Slot};

    let site = site(false).await;
    seed_catalog(&site.ctx.db).await;

    let response = read(&site, "dice_pool", &json!({ "class": "titan" })).await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    let pool: RandomPool = response.json();
    let shaders: Vec<u32> = pool.shaders.iter().map(|entry| entry.hash).collect();
    assert_eq!(shaders, [SHADER]);
    let mut ornaments: Vec<(Slot, u32)> = pool
        .ornaments
        .iter()
        .map(|ornament| (ornament.slot, ornament.entry.hash))
        .collect();
    ornaments.sort();
    assert_eq!(
        ornaments,
        [
            (Slot::Helmet, SHARED_HELMET_ORNAMENT),
            (Slot::Arms, TITAN_ARMS_ORNAMENT)
        ]
    );
}

#[tokio::test]
#[serial]
async fn account_reads_are_private_and_no_read_allows_other_origins() {
    let site = owning_site().await;
    let social = legacy_outfit(&site.ctx, "Private", true).await;
    let reads = [
        ("outfit_social", json!({ "code": social })),
        ("saved_codes", json!({})),
        ("saved_page", json!({ "page": 1 })),
        ("my_outfits_page", json!({ "page": 1 })),
        ("my_outfit_codes", json!({})),
        ("me", json!({})),
        ("character_outfit", json!({ "id": FEMALE_TITAN })),
        ("loadouts_overview", json!({})),
        ("owned", json!({})),
        (
            "catalog",
            json!({ "query": {
                "kind": "armor", "class": "titan", "slot": "helmet",
                "text": "", "page": 1, "owned": true,
            } }),
        ),
    ];
    for (name, args) in &reads {
        let response = read(&site, name, args).await;
        assert_eq!(response.status_code(), 200, "{name}: {}", response.text());
        assert_eq!(
            response.header("cache-control"),
            "private, no-store",
            "{name}"
        );
    }

    let foreign = (
        HeaderName::from_static("origin"),
        HeaderValue::from_static("https://example.org"),
    );
    let public = [
        (
            "gallery",
            json!({ "query": { "sort": "recent", "page": 1 } }),
        ),
        ("item", json!({ "hash": TITAN_HELMET })),
        ("saved_codes", json!({})),
    ];
    for (name, args) in public.iter().chain(&reads) {
        let query = serde_qs::to_string(args).expect("arguments encode");
        let response = site
            .server
            .get(&format!("/rpc/{name}?{query}"))
            .add_header(foreign.0.clone(), foreign.1.clone())
            .await;
        assert!(
            response
                .maybe_header("access-control-allow-origin")
                .is_none(),
            "{name}"
        );
    }
    let preflight = site
        .server
        .method(axum::http::Method::OPTIONS, "/rpc/gallery")
        .add_header(foreign.0, foreign.1)
        .add_header(
            HeaderName::from_static("access-control-request-method"),
            HeaderValue::from_static("GET"),
        )
        .await;
    assert!(
        preflight
            .maybe_header("access-control-allow-origin")
            .is_none()
    );
}

#[tokio::test]
#[serial]
async fn writes_have_their_effect_where_rest_sees_it() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    let created = rpc_save(&site, &outfit_body("Frost")).await;
    assert_eq!(created.status_code(), 200, "{}", created.text());
    let code = created.json::<Value>()["code"]
        .as_str()
        .expect("code")
        .to_owned();
    assert_eq!(code.len(), 8);
    let read = site.server.get(&format!("/api/outfits/{code}")).await;
    assert_eq!(read.json::<Value>()["name"], "Frost");

    let saved = write(&site, "set_saved", &json!({ "code": code, "saved": true })).await;
    assert_eq!(saved.status_code(), 200, "{}", saved.text());
    let codes = site.server.get("/api/me/saved-codes").await;
    assert_eq!(codes.json::<Vec<String>>(), std::slice::from_ref(&code));
    let unsaved = write(&site, "set_saved", &json!({ "code": code, "saved": false })).await;
    assert_eq!(unsaved.status_code(), 200, "{}", unsaved.text());
    assert!(
        site.server
            .get("/api/me/saved-codes")
            .await
            .json::<Vec<String>>()
            .is_empty()
    );

    let deleted = write(&site, "delete_outfit", &json!({ "code": code })).await;
    assert_eq!(deleted.status_code(), 200, "{}", deleted.text());
    assert_eq!(
        site.server
            .get(&format!("/api/outfits/{code}"))
            .await
            .status_code(),
        404
    );

    let out = write(&site, "sign_out", &json!({})).await;
    assert_eq!(out.status_code(), 200, "{}", out.text());
    assert_eq!(out.cookie("dfl_session").value(), "");
    assert_eq!(
        site.server.get("/api/me").await.json::<Value>()["signed_in"],
        false
    );
}

#[tokio::test]
#[serial]
async fn both_doors_refuse_alike() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    // An outfit of another account, made before this visitor signs in.
    let other = account(&site.ctx, "4611686019", "Other#2").await;
    let theirs = create_as(&site.server, &other, &outfit_body("Theirs")).await;

    let gone = "nothere1";
    let outfit = outfit_body("Frost");
    let wear_body = wear_payload();
    let wear_args = |id: &str| json!({ "id": id, "payload": wear_body["payload"], "code": null });
    let table =
        |label: &str, rest: &TestResponse, rpc: &TestResponse, expected: (u16, ErrorCode)| {
            assert_eq!(
                refused_by_rest(rest),
                expected,
                "{label}: REST {}",
                rest.text()
            );
            assert_eq!(refused(rpc), expected, "{label}: rpc {}", rpc.text());
        };

    // Signed out.
    let unauthorized = (401, ErrorCode::Unauthorized);
    table(
        "save, signed out",
        &rest_save(&site, &outfit).await,
        &rpc_save(&site, &outfit).await,
        unauthorized,
    );
    table(
        "delete, signed out",
        &site.server.delete(&format!("/api/outfits/{theirs}")).await,
        &write(&site, "delete_outfit", &json!({ "code": theirs })).await,
        unauthorized,
    );
    table(
        "set_saved, signed out",
        &site.server.put(&format!("/api/me/saved/{theirs}")).await,
        &write(
            &site,
            "set_saved",
            &json!({ "code": theirs, "saved": true }),
        )
        .await,
        unauthorized,
    );
    table(
        "wear, signed out",
        &site
            .server
            .post(&wear_url(FEMALE_TITAN))
            .json(&wear_body)
            .await,
        &write(&site, "wear", &wear_args(FEMALE_TITAN)).await,
        unauthorized,
    );
    table(
        "saved_page, signed out",
        &site.server.get("/api/me/saved").await,
        &read(&site, "saved_page", &json!({ "page": 1 })).await,
        unauthorized,
    );
    table(
        "owned catalog, signed out",
        &site.server.get("/api/catalog?kind=armor&owned=true").await,
        &read(
            &site,
            "catalog",
            &json!({ "query": {
                "kind": "armor", "class": "titan", "slot": "helmet",
                "text": "", "page": 1, "owned": true,
            } }),
        )
        .await,
        unauthorized,
    );

    sign_in(&site).await;
    table(
        "delete, not the author",
        &site.server.delete(&format!("/api/outfits/{theirs}")).await,
        &write(&site, "delete_outfit", &json!({ "code": theirs })).await,
        (403, ErrorCode::Forbidden),
    );
    let not_found = (404, ErrorCode::NotFound);
    table(
        "delete, unknown",
        &site.server.delete(&format!("/api/outfits/{gone}")).await,
        &write(&site, "delete_outfit", &json!({ "code": gone })).await,
        not_found,
    );
    table(
        "set_saved, unknown",
        &site.server.put(&format!("/api/me/saved/{gone}")).await,
        &write(&site, "set_saved", &json!({ "code": gone, "saved": true })).await,
        not_found,
    );
    table(
        "wear, unknown character",
        &site.server.post(&wear_url("42")).json(&wear_body).await,
        &write(&site, "wear", &wear_args("42")).await,
        not_found,
    );
    table(
        "wear, another class",
        &site
            .server
            .post(&wear_url(MALE_HUNTER))
            .json(&wear_body)
            .await,
        &write(&site, "wear", &wear_args(MALE_HUNTER)).await,
        (400, ErrorCode::BadRequest),
    );
    table(
        "item, unknown",
        &site.server.get("/api/items/999999").await,
        &read(&site, "item", &json!({ "hash": 999_999 })).await,
        not_found,
    );
    table(
        "outfit, unknown",
        &site.server.get(&format!("/api/outfits/{gone}")).await,
        &read(&site, "outfit", &json!({ "code": gone })).await,
        not_found,
    );
    table(
        "character, unknown",
        &site.server.get("/api/me/characters/42/outfit").await,
        &read(&site, "character_outfit", &json!({ "id": "42" })).await,
        not_found,
    );

    let (rest, rpc) = (
        rest_save(&site, &nameless_body()).await,
        rpc_save(&site, &nameless_body()).await,
    );
    table(
        "save, invalid",
        &rest,
        &rpc,
        (422, ErrorCode::InvalidOutfit),
    );
    // The fields that are wrong are the same too.
    let FnError::Api { body, .. } = rpc.json::<FnError>() else {
        panic!("{}", rpc.text());
    };
    assert!(
        body.errors
            .as_ref()
            .is_some_and(|errors| errors.contains_key("name"))
    );
    assert_eq!(rest.json::<ErrorBody>().errors, body.errors);

    // Bungie withholds the inventory: the owned filter cannot answer.
    site.fake.inventory_scope.store(false, Ordering::SeqCst);
    let owned = json!({ "query": {
        "kind": "armor", "class": "titan", "slot": "helmet",
        "text": "", "page": 1, "owned": true,
    } });
    site.server.get("/api/me/owned?refresh=1").await;
    table(
        "owned catalog, no scope",
        &site.server.get("/api/catalog?kind=armor&owned=true").await,
        &read(&site, "catalog", &owned).await,
        (409, ErrorCode::OwnedUnavailable),
    );
    let refusal = read(&site, "catalog", &owned).await;
    assert!(
        refusal.json::<FnError>().refuses_owned_filter(),
        "{}",
        refusal.text()
    );
}

#[tokio::test]
#[serial]
async fn a_server_that_does_not_sign_in_says_so_on_both_doors() {
    let site = site(false).await;
    let rest = site.server.get("/api/me/loadouts").await;
    let rpc = read(&site, "loadouts_overview", &json!({})).await;
    assert_eq!(refused_by_rest(&rest), (503, ErrorCode::SignInUnavailable));
    assert_eq!(refused(&rpc), (503, ErrorCode::SignInUnavailable));
    // Who is signed in is still answered: nobody, and no sign-in offered.
    let me = read(&site, "me", &json!({})).await;
    assert_eq!(me.json::<Value>()["available"], false);
}

#[tokio::test]
#[serial]
async fn malformed_calls_are_bad_requests() {
    let site = site(true).await;
    sign_in(&site).await;
    let cases = [
        (
            "a read without its arguments",
            read(&site, "gallery", &json!({})).await,
        ),
        (
            "a read with a word it does not know",
            read(
                &site,
                "gallery",
                &json!({ "query": { "sort": "sideways", "page": 1 } }),
            )
            .await,
        ),
        (
            "a write of the wrong shape",
            write(&site, "save_outfit", &json!({ "outfit": 5 })).await,
        ),
        (
            "a write that is not JSON",
            site.server
                .post("/rpc/set_saved")
                .content_type("application/json")
                .text("{")
                .await,
        ),
    ];
    for (label, response) in cases {
        assert_eq!(refused(&response), (400, ErrorCode::BadRequest), "{label}");
    }
}

#[tokio::test]
#[serial]
async fn only_the_methods_of_the_functions_get_through() {
    use leptos::server_fn::axum::server_fn_paths;

    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    let mut posts = 0;
    for (path, method) in server_fn_paths() {
        if method != axum::http::Method::POST {
            continue;
        }
        posts += 1;
        // A link or an image cannot trigger a write.
        let response = site.server.get(path).await;
        assert!(
            matches!(response.status_code().as_u16(), 400..=405),
            "{path}: {}",
            response.status_code()
        );
    }
    // The six writes that predate the social side, and its four.
    assert_eq!(posts, 10);
    assert_eq!(
        site.server.get("/api/me").await.json::<Value>()["signed_in"],
        true
    );
}

#[tokio::test]
#[serial]
async fn a_post_from_another_origin_is_refused_on_every_function() {
    use leptos::server_fn::axum::server_fn_paths;

    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    let mut posts = 0;
    for (path, method) in server_fn_paths() {
        if method != axum::http::Method::POST {
            continue;
        }
        posts += 1;
        let response = site
            .server
            .post(path)
            .add_header(
                HeaderName::from_static("origin"),
                HeaderValue::from_static("https://example.org"),
            )
            .json(&json!({}))
            .await;
        assert_eq!(
            refused_by_rest(&response),
            (403, ErrorCode::CrossOriginRequest),
            "{path}"
        );
    }
    // The six writes that predate the social side, and its four.
    assert_eq!(posts, 10);
}

#[tokio::test]
#[serial]
async fn one_budget_of_saves_serves_both_doors() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    // config/test.yaml: a burst of 12. Attempts count, saved or refused.
    for _ in 0..6 {
        assert_eq!(rest_save(&site, &nameless_body()).await.status_code(), 422);
        assert_eq!(rpc_save(&site, &nameless_body()).await.status_code(), 422);
    }
    let by_rest = rest_save(&site, &outfit_body("Frost")).await;
    let by_rpc = rpc_save(&site, &outfit_body("Frost")).await;
    assert_eq!(refused_by_rest(&by_rest), (429, ErrorCode::RateLimited));
    assert_eq!(refused(&by_rpc), (429, ErrorCode::RateLimited));
    for response in [&by_rest, &by_rpc] {
        let wait: u64 = response
            .header("retry-after")
            .to_str()
            .expect("ascii")
            .parse()
            .expect("seconds");
        assert!(wait > 0, "{wait}");
    }
    let FnError::Api { retry_after, .. } = by_rpc.json::<FnError>() else {
        panic!("{}", by_rpc.text());
    };
    assert!(retry_after.is_some_and(|wait| wait > 0));
}

#[tokio::test]
#[serial]
async fn both_doors_stop_at_the_outfits_an_account_may_keep() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    // config/test.yaml: at most 8 stored, under the burst of 12.
    for index in 0..8 {
        let body = outfit_body(&format!("Frost {index}"));
        assert_eq!(rpc_save(&site, &body).await.status_code(), 200);
    }
    let rest = rest_save(&site, &outfit_body("One more")).await;
    let rpc = rpc_save(&site, &outfit_body("One more")).await;
    assert_eq!(refused_by_rest(&rest), (422, ErrorCode::OutfitLimit));
    assert_eq!(refused(&rpc), (422, ErrorCode::OutfitLimit));
}

#[tokio::test]
#[serial]
async fn the_largest_preview_goes_through_both_doors() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    // As long as a preview may be: 1200 x 630, padded to the byte.
    let image = webp(1200, 630, 0);
    let image = webp(1200, 630, IMAGE_MAX_BYTES - image.len() - 8);
    assert_eq!(image.len(), IMAGE_MAX_BYTES);
    let mut body = outfit_body("Framed");
    body["image"] = json!(STANDARD.encode(&image));
    let by_rest = rest_save(&site, &body).await;
    let by_rpc = rpc_save(&site, &body).await;
    assert_eq!(by_rest.status_code(), 201, "{}", by_rest.text());
    assert_eq!(by_rpc.status_code(), 200, "{}", by_rpc.text());
    for response in [by_rest, by_rpc] {
        let code = response.json::<Value>()["code"]
            .as_str()
            .expect("code")
            .to_owned();
        let stored = site.server.get(&format!("/api/outfits/{code}/image")).await;
        assert_eq!(stored.status_code(), 200);
        assert_eq!(stored.as_bytes().len(), IMAGE_MAX_BYTES);
    }
}

#[tokio::test]
#[serial]
async fn a_run_streams_the_same_lines_on_both_doors() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    let payload = wear_payload()["payload"].clone();

    let by_rest = site
        .server
        .post(&wear_url(FEMALE_TITAN))
        .json(&json!({ "payload": payload }))
        .await;
    assert_eq!(by_rest.status_code(), 200, "{}", by_rest.text());
    let by_rpc = write(
        &site,
        "wear",
        &json!({ "id": FEMALE_TITAN, "payload": payload, "code": null }),
    )
    .await;
    assert_eq!(by_rpc.status_code(), 200, "{}", by_rpc.text());
    assert_eq!(by_rpc.header("content-type"), "application/octet-stream");
    assert_eq!(by_rpc.header("cache-control"), "private, no-store");
    let lines = wear_lines(&by_rpc.text());
    assert_eq!(lines, wear_lines(&by_rest.text()));
    assert_eq!(lines.first().expect("a plan")["event"], "plan");
    assert_eq!(lines.last().expect("an end")["event"], "end");
}

#[tokio::test]
#[serial]
async fn one_run_at_a_time_across_both_doors() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    let payload = wear_payload()["payload"].clone();
    let args = json!({ "id": FEMALE_TITAN, "payload": payload, "code": null });

    site.fake.hold_inserts.store(true, Ordering::SeqCst);
    let (first, refusals) = tokio::join!(write(&site, "wear", &args), async {
        first_change_sent(&site).await;
        let by_rpc = write(&site, "wear", &args).await;
        let by_rest = site
            .server
            .post(&wear_url(FEMALE_TITAN))
            .json(&json!({ "payload": payload }))
            .await;
        site.fake.hold_inserts.store(false, Ordering::SeqCst);
        (by_rest, by_rpc)
    });
    let (by_rest, by_rpc) = refusals;
    assert_eq!(first.status_code(), 200, "{}", first.text());
    assert_eq!(refused_by_rest(&by_rest), (409, ErrorCode::ApplyInProgress));
    assert_eq!(refused(&by_rpc), (409, ErrorCode::ApplyInProgress));
}

#[tokio::test]
#[serial]
async fn the_page_of_an_outfit_counts_a_view_and_the_function_does_not() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    let created = rpc_save(&site, &outfit_body("Seen")).await;
    let code = created.json::<Value>()["code"]
        .as_str()
        .expect("code")
        .to_owned();
    let views = || async {
        site.server
            .get(&format!("/api/outfits/{code}"))
            .await
            .json::<Value>()["views"]
            .as_i64()
            .expect("views")
    };

    for _ in 0..3 {
        let read = read(&site, "outfit", &json!({ "code": code })).await;
        assert_eq!(read.status_code(), 200, "{}", read.text());
    }
    assert_eq!(views().await, 0);
    let page = site.server.get(&format!("/o/{code}")).await;
    assert_eq!(page.status_code(), 200);
    assert_eq!(views().await, 1);
}

/// Serves the app of `site` on a real port; where it is.
async fn serve(site: &Site) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("address"));
    let app = site
        .router
        .clone()
        .into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, app).await });
    base
}

/// The complete lines of `received`, which is a gzip stream when `gzip`, as
/// far as it has come: a cut stream gives what it holds so far.
fn lines_so_far(received: &[u8], gzip: bool) -> Vec<Value> {
    let mut text = Vec::new();
    if gzip {
        let _ = flate2::read::GzDecoder::new(received).read_to_end(&mut text);
    } else {
        text.extend_from_slice(received);
    }
    let complete = text
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |end| end + 1);
    text[..complete]
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_slice(line).expect("a JSON line"))
        .collect()
}

/// A run held at Bungie: the plan must reach the browser while the run is
/// still going, as the browser asks for it (`gzip`) or not.
async fn the_plan_arrives_before_the_run_ends(accept_encoding: Option<&str>) {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    let session = sign_in(&site).await;
    let base = serve(&site).await;
    let payload = wear_payload()["payload"].clone();

    site.fake.hold_inserts.store(true, Ordering::SeqCst);
    // Undecoded: the test reads what the server sends.
    let mut request = reqwest::Client::builder()
        .no_gzip()
        .build()
        .expect("client")
        .post(format!("{base}/rpc/wear"))
        .header("cookie", format!("dfl_session={session}"))
        .json(&json!({ "id": FEMALE_TITAN, "payload": payload, "code": null }));
    if let Some(encoding) = accept_encoding {
        request = request.header("accept-encoding", encoding);
    }
    let response = request.send().await.expect("the server answers");
    assert_eq!(response.status(), 200);
    let gzip = response
        .headers()
        .get("content-encoding")
        .is_some_and(|encoding| encoding == "gzip");
    assert_eq!(gzip, accept_encoding.is_some(), "{:?}", response.headers());
    let mut chunks = response.bytes_stream();
    let mut received = Vec::new();

    let plan = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let chunk = chunks
                .next()
                .await
                .expect("the answer is not over")
                .expect("a chunk");
            received.extend_from_slice(&chunk);
            if let Some(first) = lines_so_far(&received, gzip).into_iter().next() {
                return first;
            }
        }
    })
    .await
    .expect("the plan came while the run was held at Bungie");
    assert_eq!(plan["event"], "plan");
    // Held: Bungie has the first change, the run is not over.
    first_change_sent(&site).await;
    assert!(
        lines_so_far(&received, gzip)
            .iter()
            .all(|line| line["event"] != "end")
    );

    site.fake.hold_inserts.store(false, Ordering::SeqCst);
    while let Some(chunk) = chunks.next().await {
        received.extend_from_slice(&chunk.expect("a chunk"));
    }
    let lines = lines_so_far(&received, gzip);
    assert_eq!(lines.first().expect("a plan"), &plan);
    let end = lines.last().expect("an end");
    assert_eq!(
        (end["event"].as_str(), end["status"].as_str()),
        (Some("end"), Some("done"))
    );
}

#[tokio::test]
#[serial]
async fn the_plan_of_a_run_comes_while_it_runs() {
    the_plan_arrives_before_the_run_ends(None).await;
}

#[tokio::test]
#[serial]
async fn the_plan_of_a_run_comes_while_it_runs_to_a_browser_that_takes_gzip() {
    the_plan_arrives_before_the_run_ends(Some("gzip")).await;
}
