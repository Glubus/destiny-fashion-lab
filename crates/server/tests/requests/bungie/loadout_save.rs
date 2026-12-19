//! Saving an outfit into an in-game loadout.

use super::*;

#[tokio::test]
#[serial]
async fn saves_the_outfit_into_an_in_game_loadout() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    let response = site
        .server
        .post(&loadout_url(FEMALE_TITAN, 1))
        .json(&wear_payload())
        .await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    assert_eq!(wear_report(&response.text())["status"], "done");
    // The slot goes on the character first, the shaders on its gear next, and
    // the result goes back into the same slot under the name, icon and color
    // it had.
    let calls = site.fake.calls.lock().expect("calls lock").clone();
    let acted: Vec<&str> = calls
        .iter()
        .map(String::as_str)
        .filter(|call| {
            ["equip", "insert", "snapshot"]
                .iter()
                .any(|k| call.starts_with(k))
        })
        .collect();
    assert_eq!(
        acted.first().copied(),
        Some(format!("equip access-1 {FEMALE_TITAN} 3 1").as_str())
    );
    assert_eq!(acted.iter().filter(|c| c.starts_with("insert")).count(), 3);
    assert_eq!(
        acted.last().copied(),
        Some(format!("snapshot access-1 {FEMALE_TITAN} 3 1 color20 icon30 name10").as_str())
    );
    assert_eq!(site.fake.calls("equip").len(), 1);
    assert_eq!(site.fake.calls("snapshot").len(), 1);
}

#[tokio::test]
#[serial]
async fn an_empty_loadout_slot_is_refused_before_anything_changes() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    // Slot 0 was never saved, slot 9 does not exist.
    for index in [0, 9] {
        let response = site
            .server
            .post(&loadout_url(FEMALE_TITAN, index))
            .json(&wear_payload())
            .await;
        assert_eq!(response.status_code(), 400, "{index}: {}", response.text());
    }
    assert!(site.fake.calls("equip").is_empty());
    assert!(site.fake.calls("insert").is_empty());
    assert!(site.fake.calls("snapshot").is_empty());
}

#[tokio::test]
#[serial]
async fn a_character_in_an_activity_changes_nothing_in_the_loadout() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    // DestinyCharacterNotInTower
    site.fake.equip_refusal.store(1634, Ordering::SeqCst);

    let response = site
        .server
        .post(&loadout_url(FEMALE_TITAN, 1))
        .json(&wear_payload())
        .await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    assert_eq!(
        wear_lines(&response.text()),
        [json!({ "event": "end", "status": "character_busy" })]
    );
    assert!(site.fake.calls("insert").is_empty());
    assert!(site.fake.calls("snapshot").is_empty());
}

#[tokio::test]
#[serial]
async fn says_when_the_gear_changed_but_the_loadout_was_not_saved() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    site.fake.snapshot_fails.store(true, Ordering::SeqCst);

    let response = site
        .server
        .post(&loadout_url(FEMALE_TITAN, 1))
        .json(&wear_payload())
        .await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    let lines = wear_lines(&response.text());
    assert_eq!(
        lines.last(),
        Some(&json!({ "event": "end", "status": "loadout_not_saved" }))
    );
    assert_eq!(site.fake.calls("insert").len(), 3);
}

#[tokio::test]
#[serial]
async fn a_visitor_cannot_touch_a_loadout() {
    let site = site(true).await;
    let response = site
        .server
        .post(&loadout_url(FEMALE_TITAN, 1))
        .json(&wear_payload())
        .await;
    assert_eq!(response.status_code(), 401);
    assert!(site.fake.calls("equip").is_empty());
}
