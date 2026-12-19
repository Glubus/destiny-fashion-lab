//! What an account owns, and the catalog filtered by it.

use super::*;

#[tokio::test]
#[serial]
async fn lists_what_the_account_owns_from_every_source_and_every_look() {
    let site = owning_site().await;

    let response = site.server.get("/api/me/owned").await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    assert_eq!(response.header("cache-control"), "private, no-store");
    // The helmet and the weapon are worn, the gauntlets in the vault (their
    // reissue shares the look), the exotic ornament is an unlocked plug and
    // the shared ornament an acquired collectible. The locked shader, the
    // unacquired helmet and what the catalog lacks are not there.
    assert_eq!(
        response.json::<Value>(),
        json!({
            "status": "ready",
            "hashes": [
                TITAN_EXOTIC_HELMET,
                TITAN_ARMS,
                REISSUED_ARMS,
                TITAN_EXOTIC_HELMET_ORNAMENT,
                SHARED_HELMET_ORNAMENT,
                WEAPON,
            ],
        })
    );
}

#[tokio::test]
#[serial]
async fn reuses_the_answer_for_five_minutes_unless_refreshed() {
    let site = owning_site().await;
    for _ in 0..2 {
        assert_eq!(site.server.get("/api/me/owned").await.status_code(), 200);
    }
    assert_eq!(profile_reads(&site), 1);
    assert_eq!(
        site.server
            .get("/api/me/owned?refresh=1")
            .await
            .status_code(),
        200
    );
    assert_eq!(profile_reads(&site), 2);
}

#[tokio::test]
#[serial]
async fn owned_needs_a_session() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    assert_eq!(site.server.get("/api/me/owned").await.status_code(), 401);
}

#[tokio::test]
#[serial]
async fn owned_says_when_the_scope_is_missing_or_bungie_is_down() {
    let site = owning_site().await;
    site.fake.inventory_scope.store(false, Ordering::SeqCst);
    let response = site.server.get("/api/me/owned").await;
    assert_eq!(response.status_code(), 200);
    assert_eq!(
        response.json::<Value>(),
        json!({ "status": "needs_inventory_scope", "hashes": [] })
    );

    site.fake.inventory_scope.store(true, Ordering::SeqCst);
    site.fake.collectibles_fail.store(true, Ordering::SeqCst);
    let response = site.server.get("/api/me/owned").await;
    assert_eq!(response.status_code(), 200);
    assert_eq!(
        response.json::<Value>(),
        json!({ "status": "unavailable", "hashes": [] })
    );

    // A failure is not remembered: Bungie back means the real answer.
    site.fake.collectibles_fail.store(false, Ordering::SeqCst);
    let response = site.server.get("/api/me/owned").await;
    assert_eq!(response.json::<Value>()["status"], "ready");
}

#[tokio::test]
#[serial]
async fn the_catalog_lists_what_the_account_owns_one_entry_per_look() {
    let site = owning_site().await;

    let response = site.server.get("/api/catalog?owned=true&kind=armor").await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    let page = response.json::<Value>();
    let hashes: Vec<u64> = page["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["hash"].as_u64().expect("hash"))
        .collect();
    // The gauntlets' newest copy only; Wing Hood, Iron Will Helm are not owned.
    assert_eq!(
        hashes,
        [u64::from(TITAN_EXOTIC_HELMET), u64::from(REISSUED_ARMS)]
    );
    assert_eq!(page["total_items"], 2);

    site.fake.inventory_scope.store(false, Ordering::SeqCst);
    site.server.get("/api/me/owned?refresh=1").await;
    let response = site.server.get("/api/catalog?owned=true").await;
    assert_eq!(response.status_code(), 409);
}

#[tokio::test]
#[serial]
async fn the_owned_catalog_needs_a_session() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    assert_eq!(
        site.server
            .get("/api/catalog?owned=true")
            .await
            .status_code(),
        401
    );
    assert_eq!(site.server.get("/api/catalog").await.status_code(), 200);
}
