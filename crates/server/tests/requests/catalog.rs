use loco_rs::testing::prelude::*;
use serde_json::Value;
use serial_test::serial;
use server::app::App;

use crate::fixtures::{
    DESTINY1_HELMET_NAME, EXOTIC_HELMET_SOURCE, REISSUED_ARMS, SHADER, SHARED_HELMET_ORNAMENT,
    TITAN_EXOTIC_HELMET, TITAN_EXOTIC_HELMET_ORNAMENT, TITAN_HELMET, WEAPON, animating,
    seed_catalog, seed_destiny1, seed_reissue_and_collectibles,
};

fn hashes(page: &Value) -> Vec<u64> {
    page["items"]
        .as_array()
        .expect("items array")
        .iter()
        .map(|item| item["hash"].as_u64().expect("hash"))
        .collect()
}

#[tokio::test]
#[serial]
async fn filters_by_kind_class_and_slot() {
    request::<App, _, _>(|request, ctx| async move {
        seed_catalog(&ctx.db).await;

        let armor = request
            .get("/api/catalog?kind=armor&class=titan&slot=helmet")
            .await;
        armor.assert_status_ok();
        let armor: Value = armor.json();
        // Sorted by name: "Helm of Saint-14" < "Iron Will Helm".
        assert_eq!(
            hashes(&armor),
            [u64::from(TITAN_EXOTIC_HELMET), u64::from(TITAN_HELMET)]
        );
        assert_eq!(armor["items"][0]["exotic"], true);
        assert_eq!(armor["items"][0]["source"], EXOTIC_HELMET_SOURCE);
        assert!(armor["items"][1]["source"].is_null());

        let item = request
            .get(&format!("/api/items/{TITAN_EXOTIC_HELMET}"))
            .await;
        item.assert_status_ok();
        let item: Value = item.json();
        assert_eq!(item["source"], EXOTIC_HELMET_SOURCE);
        assert!(
            armor["items"][0].get("asset").is_none(),
            "lists carry no asset"
        );

        // Shared ornaments fit every class; hunter ones don't.
        let ornaments: Value = request
            .get("/api/catalog?kind=ornament&class=titan&slot=helmet")
            .await
            .json();
        assert_eq!(
            hashes(&ornaments),
            [
                u64::from(TITAN_EXOTIC_HELMET_ORNAMENT),
                u64::from(SHARED_HELMET_ORNAMENT)
            ]
        );

        let weapons: Value = request.get("/api/catalog?kind=weapon").await.json();
        assert_eq!(hashes(&weapons), [u64::from(WEAPON)]);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn searches_and_paginates() {
    request::<App, _, _>(|request, ctx| async move {
        seed_catalog(&ctx.db).await;

        let page: Value = request
            .get("/api/catalog?q=iron&page_size=2&page=2")
            .await
            .json();
        let names: Vec<&str> = page["items"]
            .as_array()
            .expect("items array")
            .iter()
            .map(|item| item["name"].as_str().expect("name"))
            .collect();
        assert_eq!(names, ["Iron Will Helm"]);
        assert_eq!(page["total_items"], 3);
        assert_eq!(page["total_pages"], 2);
    })
    .await;
}

/// Adds shaders to the fixture catalog: (hash, name, dye).
async fn seed_shaders(ctx: &loco_rs::app::AppContext) {
    use catalog::{
        items::{ActiveModel, Entry, Kind, ModelExt as _},
        manifest::placement::Placement,
    };
    use dfl_types::catalog::{DyePalette, ShaderColor};
    use sea_orm::ActiveModelTrait as _;

    let shader = |hash: u32, name: &str, dye: u32| Entry {
        game: dfl_types::game::Game::Destiny2,
        hash,
        placement: Placement {
            kind: Kind::Shader,
            class: None,
            slot: None,
            exotic: false,
        },
        name: name.to_owned(),
        icon: None,
        season: None,
        collectible_hash: None,
        source: None,
        asset: serde_json::json!({ "gear": [format!("{hash}.js")] }),
        dye_slots: [(dye, 0), (7, 1)].into(),
    };
    seed_catalog(&ctx.db).await;
    // Dye 42 is the animated one.
    for entry in [
        shader(3002, "Crimson Tide", 42),
        shader(3003, "Azure", 8),
        shader(3004, "Ember", 42),
    ] {
        ActiveModel::from(entry)
            .insert(&ctx.db)
            .await
            .expect("shader inserts");
    }
    let palette = DyePalette {
        plate: ["#c81414".to_owned(), "#0f0f0f".to_owned()],
        cloth: ["#0f0f0f".to_owned(), "#c81414".to_owned()],
        suit: ["#c81414".to_owned(), "#0f0f0f".to_owned()],
    };
    let colored = |hash, colors: &[ShaderColor], palette: Option<&DyePalette>| {
        (
            dfl_types::game::Game::Destiny2,
            hash,
            catalog::items::ShaderColors {
                colors: colors.to_vec(),
                palette: palette.cloned(),
            },
        )
    };
    // Crimson Tide is red and black, Ember red only, Azure blue.
    let colors = [
        colored(
            3002,
            &[ShaderColor::Red, ShaderColor::Black],
            Some(&palette),
        ),
        colored(3003, &[ShaderColor::Blue], None),
        colored(3004, &[ShaderColor::Red], None),
    ];
    catalog::items::Model::set_colors(&ctx.db, &colors)
        .await
        .expect("colors set");
}

#[tokio::test]
#[serial]
async fn filters_shaders_by_effect_and_color() {
    request::<App, _, _>(|request, ctx| async move {
        ctx.shared_store
            .insert(std::sync::Arc::new(animating(&[42])));
        seed_shaders(&ctx).await;
        let found = |query: &'static str| {
            let request = &request;
            async move {
                let page = request.get(&format!("/api/catalog?{query}")).await;
                page.assert_status_ok();
                hashes(&page.json())
            }
        };

        // By name: "Azure" < "Crimson Tide" < "Ember" < "Iron Battalion".
        assert_eq!(found("kind=shader").await, [3003, 3002, 3004, 3001]);
        assert_eq!(found("kind=shader&effect=true").await, [3002, 3004]);
        assert_eq!(found("kind=shader&effect=false").await.len(), 4);
        assert_eq!(found("kind=shader&colors=red").await, [3002, 3004]);
        assert_eq!(found("kind=shader&colors=blue").await, [3003]);
        assert!(found("kind=shader&colors=green").await.is_empty());
        // Two colors: the shaders that have both, in any order.
        assert_eq!(found("kind=shader&colors=red,black").await, [3002]);
        assert_eq!(found("kind=shader&colors=black,red").await, [3002]);
        assert!(found("kind=shader&colors=red,blue").await.is_empty());
        // Past two, the rest is ignored.
        assert_eq!(found("kind=shader&colors=red,black,blue").await, [3002]);
        assert_eq!(
            found("kind=shader&effect=true&colors=red&q=ember").await,
            [3004]
        );
        assert!(
            found("kind=shader&effect=true&colors=blue")
                .await
                .is_empty()
        );

        // Only shaders have an effect and a color.
        assert_eq!(
            found("kind=armor&class=titan&slot=helmet&effect=true&colors=red")
                .await
                .len(),
            2
        );
        assert_eq!(found("effect=true&colors=red").await, found("").await);

        for bad in ["teal", "red,teal"] {
            let status = request
                .get(&format!("/api/catalog?kind=shader&colors={bad}"))
                .await
                .status_code();
            assert_eq!(status, 400, "{bad}");
        }

        // The palette is in the entries.
        let page = request.get("/api/catalog?kind=shader&colors=black").await;
        let palette = &page.json::<Value>()["items"][0]["palette"];
        assert_eq!(palette["plate"], serde_json::json!(["#c81414", "#0f0f0f"]));
        let page = request.get("/api/catalog?kind=shader&colors=blue").await;
        assert!(page.json::<Value>()["items"][0]["palette"].is_null());
    })
    .await;
}

#[tokio::test]
#[serial]
async fn rejects_unknown_filter_values() {
    request::<App, _, _>(|request, _ctx| async move {
        let response = request.get("/api/catalog?kind=ship").await;
        assert_eq!(response.status_code(), 400);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn shows_an_item_with_its_asset() {
    request::<App, _, _>(|request, ctx| async move {
        seed_catalog(&ctx.db).await;

        let item = request
            .get(&format!("/api/items/{TITAN_EXOTIC_HELMET}"))
            .await;
        item.assert_status_ok();
        let item: Value = item.json();
        assert_eq!(item["name"], "Helm of Saint-14");
        assert_eq!(item["class"], "titan");
        assert_eq!(item["slot"], "helmet");
        assert_eq!(item["asset"]["gear"][0], "1001.js");
        assert_eq!(item["dye_slots"], serde_json::json!({ "11001": 0 }));

        let missing = request.get("/api/items/9999").await;
        assert_eq!(missing.status_code(), 404);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn each_game_has_its_own_items_under_a_shared_hash() {
    request::<App, _, _>(|request, ctx| async move {
        seed_catalog(&ctx.db).await;
        seed_destiny1(&ctx.db).await;

        // Without a game, Destiny 2's: what every link made before asks.
        let item: Value = request
            .get(&format!("/api/items/{TITAN_EXOTIC_HELMET}"))
            .await
            .json();
        assert_eq!(item["name"], "Helm of Saint-14");
        assert_eq!(item["game"], "destiny2");
        let item: Value = request
            .get(&format!("/api/items/{TITAN_EXOTIC_HELMET}?game=destiny1"))
            .await
            .json();
        assert_eq!(item["name"], DESTINY1_HELMET_NAME);
        assert_eq!(item["game"], "destiny1");
        let missing = request
            .get(&format!("/api/items/{TITAN_HELMET}?game=destiny1"))
            .await;
        assert_eq!(missing.status_code(), 404);

        let helmets = "/api/catalog?kind=armor&class=titan&slot=helmet";
        let destiny2: Value = request.get(helmets).await.json();
        assert_eq!(
            hashes(&destiny2),
            [u64::from(TITAN_EXOTIC_HELMET), u64::from(TITAN_HELMET)]
        );
        assert_eq!(destiny2["items"][0]["name"], "Helm of Saint-14");
        let destiny1: Value = request
            .get(&format!("{helmets}&game=destiny1"))
            .await
            .json();
        assert_eq!(hashes(&destiny1), [u64::from(TITAN_EXOTIC_HELMET)]);
        assert_eq!(destiny1["items"][0]["name"], DESTINY1_HELMET_NAME);
        assert_eq!(destiny1["items"][0]["game"], "destiny1");

        let shaders: Value = request
            .get("/api/catalog?kind=shader&game=destiny1")
            .await
            .json();
        assert_eq!(hashes(&shaders), [u64::from(SHADER)]);
        assert_eq!(shaders["items"][0]["name"], "Sulfur Burnish");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn lists_one_entry_per_look_the_newest() {
    request::<App, _, _>(|request, ctx| async move {
        seed_catalog(&ctx.db).await;
        seed_reissue_and_collectibles(&ctx.db, 1, 2).await;

        let arms: Value = request
            .get("/api/catalog?kind=armor&class=titan&slot=arms")
            .await
            .json();
        // `TITAN_ARMS` and its reissue share a look: the season-1 copy shows.
        assert_eq!(hashes(&arms), [u64::from(REISSUED_ARMS)]);
        assert_eq!(arms["total_items"], 1);
    })
    .await;
}
