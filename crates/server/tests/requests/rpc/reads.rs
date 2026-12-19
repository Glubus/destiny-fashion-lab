//! The functions that read, against their REST routes.

use super::*;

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
            dfl_types::game::Game::Destiny2,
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
