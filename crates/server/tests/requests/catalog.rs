use loco_rs::testing::prelude::*;
use serde_json::Value;
use serial_test::serial;
use server::app::App;

use crate::fixtures::{
    EXOTIC_HELMET_SOURCE, REISSUED_ARMS, SHARED_HELMET_ORNAMENT, TITAN_EXOTIC_HELMET,
    TITAN_EXOTIC_HELMET_ORNAMENT, TITAN_HELMET, WEAPON, seed_catalog,
    seed_reissue_and_collectibles,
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
