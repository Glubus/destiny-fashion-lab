//! Wearing an outfit in game: the run, slot by slot.

use super::*;

#[tokio::test]
#[serial]
async fn one_outfit_run_at_a_time_per_account() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    let apply = || {
        site.server
            .post(&wear_url(FEMALE_TITAN))
            .json(&wear_payload())
    };

    site.fake.hold_inserts.store(true, Ordering::SeqCst);
    let (first, second) = tokio::join!(apply(), async {
        first_change_sent(&site).await;
        let second = apply().await;
        // Reading is not applying.
        let loadouts = site.server.get("/api/me/loadouts").await;
        site.fake.hold_inserts.store(false, Ordering::SeqCst);
        (second, loadouts)
    });
    let (second, loadouts) = second;
    assert_eq!(first.status_code(), 200, "{}", first.text());
    assert_eq!(wear_report(&first.text())["status"], "done");
    assert_eq!(second.status_code(), 409, "{}", second.text());
    assert_eq!(second.json::<Value>()["error"], "apply_in_progress");
    loadouts.assert_status_ok();
    // The refused run never reached Bungie: three changes, all the first's.
    assert_eq!(site.fake.calls("insert").len(), 3);

    // The first run ended: the account may start another.
    let third = apply().await;
    assert_eq!(third.status_code(), 200, "{}", third.text());
    assert_eq!(wear_report(&third.text())["status"], "done");
}

#[tokio::test]
#[serial]
async fn a_failed_run_frees_the_account() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    // Refused while planning.
    let unknown = site
        .server
        .post(&wear_url("42"))
        .json(&wear_payload())
        .await;
    assert_eq!(unknown.status_code(), 404, "{}", unknown.text());
    // Refused by Bungie while running.
    site.fake.move_equip_scope.store(false, Ordering::SeqCst);
    let refused = site
        .server
        .post(&wear_url(FEMALE_TITAN))
        .json(&wear_payload())
        .await;
    assert_eq!(
        wear_report(&refused.text())["status"],
        "needs_move_equip_scope"
    );
    site.fake.move_equip_scope.store(true, Ordering::SeqCst);
    let done = site
        .server
        .post(&wear_url(FEMALE_TITAN))
        .json(&wear_payload())
        .await;
    assert_eq!(done.status_code(), 200, "{}", done.text());
    assert_eq!(wear_report(&done.text())["status"], "done");
}

#[tokio::test]
#[serial]
async fn a_run_from_a_shared_outfit_counts_as_a_wear_of_it() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    let payload = json!({
        "v": 1, "class": "titan", "body": "female",
        "slots": {
            "helmet": { "item": TITAN_EXOTIC_HELMET, "ornament": TITAN_EXOTIC_HELMET_ORNAMENT },
            "arms": { "item": TITAN_ARMS, "shader": SHADER },
        },
    });
    let created = site
        .server
        .post("/api/outfits")
        .json(&json!({ "name": "Frost", "payload": payload }))
        .await;
    assert_eq!(created.status_code(), 201, "{}", created.text());
    let code = created.json::<Value>()["code"]
        .as_str()
        .expect("code")
        .to_owned();
    let wears = || async {
        site.server
            .get(&format!("/api/outfits/{code}"))
            .await
            .json::<Value>()["wears"]
            .clone()
    };
    assert_eq!(wears().await, 0);

    let wear = |code: Option<&str>| {
        site.server
            .post(&wear_url(FEMALE_TITAN))
            .json(&json!({ "payload": payload, "code": code }))
    };
    assert_eq!(
        wear_report(&wear(Some(&code)).await.text())["status"],
        "done"
    );
    assert_eq!(wears().await, 1);
    // The same account wearing it again is not another wear.
    assert_eq!(
        wear_report(&wear(Some(&code)).await.text())["status"],
        "done"
    );
    assert_eq!(wears().await, 1);
    // Not from a shared outfit: nothing to count.
    assert_eq!(wear_report(&wear(None).await.text())["status"], "done");
    assert_eq!(wears().await, 1);
    // Bungie refusing the run is no wear.
    site.fake.move_equip_scope.store(false, Ordering::SeqCst);
    let refused = wear_report(&wear(Some(&code)).await.text());
    assert_eq!(refused["status"], "needs_move_equip_scope");
    assert_eq!(wears().await, 1);
}

#[tokio::test]
#[serial]
async fn each_account_counts_once_as_a_wearer_of_an_outfit() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    let payload = json!({
        "v": 1, "class": "titan", "body": "female",
        "slots": {
            "helmet": { "item": TITAN_EXOTIC_HELMET, "ornament": TITAN_EXOTIC_HELMET_ORNAMENT },
            "arms": { "item": TITAN_ARMS, "shader": SHADER },
        },
    });
    let code = share(&site, "Frost", &payload).await;
    let wears = || async {
        site.server
            .get(&format!("/api/outfits/{code}"))
            .await
            .json::<Value>()["wears"]
            .clone()
    };
    let wear = || async {
        let response = site
            .server
            .post(&wear_url(FEMALE_TITAN))
            .json(&json!({ "payload": payload, "code": code }))
            .await;
        wear_report(&response.text())["status"].clone()
    };

    // The first account, as often as it likes: one wear.
    for _ in 0..3 {
        assert_eq!(wear().await, "done");
    }
    assert_eq!(wears().await, 1);

    // Another account is another wearer.
    *site.fake.membership.lock().expect("membership lock") = "4611686018400000001".to_owned();
    sign_in(&site).await;
    assert_eq!(wear().await, "done");
    assert_eq!(wear().await, "done");
    assert_eq!(wears().await, 2);
    assert_eq!(
        outfit_wear_counts::Entity::find()
            .all(&site.ctx.db)
            .await
            .expect("wear counts")
            .len(),
        2
    );
}

#[tokio::test]
#[serial]
async fn a_run_that_changes_nothing_is_not_a_wear() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    // What the Titan wears already (see `profile`): the helmet's ornament
    // and shader, the weapon's shader.
    let settled = json!({
        "v": 1, "class": "titan", "body": "female",
        "slots": {
            "helmet": {
                "item": TITAN_EXOTIC_HELMET, "ornament": TITAN_EXOTIC_HELMET_ORNAMENT,
                "shader": SHADER,
            },
        },
        "weapon": { "item": WEAPON, "shader": SHADER },
    });
    let code = share(&site, "Settled", &settled).await;
    let response = site
        .server
        .post(&wear_url(FEMALE_TITAN))
        .json(&json!({ "payload": settled, "code": code }))
        .await;
    assert_eq!(wear_report(&response.text())["status"], "done");
    assert!(site.fake.calls("insert").is_empty());
    let outfit = site.server.get(&format!("/api/outfits/{code}")).await;
    assert_eq!(outfit.json::<Value>()["wears"], 0);
    assert!(
        outfit_wear_counts::Entity::find()
            .all(&site.ctx.db)
            .await
            .expect("wear counts")
            .is_empty()
    );
}

#[tokio::test]
#[serial]
async fn tells_the_run_as_it_goes() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    let response = site
        .server
        .post(&wear_url(FEMALE_TITAN))
        .json(&wear_payload())
        .await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    assert_eq!(response.header("content-type"), "application/x-ndjson");
    // First what goes where, named, with what is settled already; then each
    // pending change in that order; then the end.
    let nothing = "nothing is equipped in this slot";
    assert_eq!(
        wear_lines(&response.text()),
        [
            json!({ "event": "plan", "slots": [
                {
                    "slot": "helmet", "label": "Helmet",
                    "ornament": { "name": "Frosted Retinue", "outcome": "already_in_place" },
                    "shader": { "name": "Default shader", "outcome": "pending" },
                },
                {
                    "slot": "arms", "label": "Gauntlets",
                    "ornament": { "name": "Iron Gauntlets Ornament", "outcome": "already_in_place" },
                    "shader": { "name": "Iron Battalion", "outcome": "pending" },
                },
                {
                    "slot": "chest", "label": "Chest armor",
                    "ornament": { "name": "Item 1", "outcome": "skipped", "reason": nothing },
                    "shader": { "name": "Iron Battalion", "outcome": "skipped", "reason": nothing },
                },
                {
                    "slot": "legs", "label": "Leg armor",
                    "ornament": {
                        "name": "Item 1", "outcome": "skipped",
                        "reason": "this piece has no ornament socket",
                    },
                    "shader": {
                        "name": "Iron Battalion", "outcome": "skipped",
                        "reason": "this item has no shader socket",
                    },
                },
                {
                    "slot": "weapon", "label": "Kinetic weapon",
                    "shader": { "name": "Default shader", "outcome": "pending" },
                },
            ] }),
            json!({ "event": "part", "slot": "helmet", "part": "shader", "outcome": "applied" }),
            json!({ "event": "part", "slot": "arms", "part": "shader", "outcome": "applied" }),
            json!({ "event": "part", "slot": "weapon", "part": "shader", "outcome": "applied" }),
            json!({ "event": "end", "status": "done" }),
        ]
    );
}

#[tokio::test]
#[serial]
async fn wears_an_outfit_slot_by_slot() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    let response = site
        .server
        .post(&wear_url(FEMALE_TITAN))
        .json(&wear_payload())
        .await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    assert_eq!(
        wear_report(&response.text()),
        json!({
            "status": "done",
            "slots": [
                {
                    "slot": "helmet", "label": "Helmet",
                    "ornament": { "outcome": "already_in_place" },
                    "shader": { "outcome": "applied" },
                },
                {
                    "slot": "arms", "label": "Gauntlets",
                    "ornament": { "outcome": "already_in_place" },
                    "shader": { "outcome": "applied" },
                },
                {
                    "slot": "chest", "label": "Chest armor",
                    "ornament": { "outcome": "skipped", "reason": "nothing is equipped in this slot" },
                    "shader": { "outcome": "skipped", "reason": "nothing is equipped in this slot" },
                },
                {
                    "slot": "legs", "label": "Leg armor",
                    "ornament": { "outcome": "skipped", "reason": "this piece has no ornament socket" },
                    "shader": { "outcome": "skipped", "reason": "this item has no shader socket" },
                },
                {
                    "slot": "weapon", "label": "Kinetic weapon",
                    "shader": { "outcome": "applied" },
                },
            ],
        })
    );
    // Only what was not in place is sent, one socket after the other, in
    // the slots' order: the helmet's shader goes back to the default, the
    // gauntlets get their shader, the weapon's shader goes back to the
    // default.
    assert_eq!(
        site.fake.calls("insert"),
        [
            insert_call("i1", 2, DEFAULT_SHADER),
            insert_call("i2", 1, SHADER),
            insert_call("i4", 0, DEFAULT_SHADER),
        ]
    );
}

#[tokio::test]
#[serial]
async fn restores_the_default_ornament_when_the_outfit_has_none() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    let payload = json!({ "payload": {
        "v": 1, "class": "titan", "body": "female",
        "slots": { "helmet": { "item": TITAN_EXOTIC_HELMET, "shader": SHADER } },
    } });
    let response = site
        .server
        .post(&wear_url(FEMALE_TITAN))
        .json(&payload)
        .await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    let report = wear_report(&response.text());
    assert_eq!(
        report["slots"][0]["ornament"],
        json!({ "outcome": "applied" })
    );
    assert_eq!(
        report["slots"][0]["shader"],
        json!({ "outcome": "already_in_place" })
    );
    assert_eq!(
        site.fake.calls("insert"),
        [insert_call("i1", 1, DEFAULT_ORNAMENT)]
    );
}

#[tokio::test]
#[serial]
async fn an_ornament_that_does_not_fit_is_not_sent() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    // A hunter's ornament on the helmet, a helmet's ornament on the
    // gauntlets.
    let payload = json!({ "payload": {
        "v": 1, "class": "titan", "body": "female",
        "slots": {
            "helmet": { "item": TITAN_EXOTIC_HELMET, "ornament": HUNTER_HELMET_ORNAMENT },
            "arms": { "item": TITAN_ARMS, "ornament": TITAN_EXOTIC_HELMET_ORNAMENT },
        },
    } });
    let report = wear_report(
        &site
            .server
            .post(&wear_url(FEMALE_TITAN))
            .json(&payload)
            .await
            .text(),
    );
    assert_eq!(
        report["slots"][0]["ornament"],
        json!({ "outcome": "skipped", "reason": "Hunter Hood Ornament is not for titan" })
    );
    assert_eq!(
        report["slots"][1]["ornament"],
        json!({ "outcome": "skipped", "reason": "Frosted Retinue is not for arms" })
    );
    assert!(
        site.fake.calls("insert").iter().all(|call| !call
            .ends_with(&format!(" {HUNTER_HELMET_ORNAMENT}"))
            && !call.ends_with(&format!(" {TITAN_EXOTIC_HELMET_ORNAMENT}"))),
        "{:?}",
        site.fake.calls("insert")
    );
}

#[tokio::test]
#[serial]
async fn reports_what_bungie_refuses_per_slot() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    // The shader is not unlocked; the default shader is refused by rule.
    site.fake
        .refusals
        .lock()
        .expect("refusals lock")
        .extend([(SHADER, 1680), (DEFAULT_SHADER, 1676)]);

    let report = wear_report(
        &site
            .server
            .post(&wear_url(FEMALE_TITAN))
            .json(&wear_payload())
            .await
            .text(),
    );
    assert_eq!(report["status"], "done", "a refusal is not an abort");
    assert_eq!(
        report["slots"][1]["shader"],
        json!({
            "outcome": "skipped",
            "reason": "not unlocked on your account, or not available for this piece",
        })
    );
    assert_eq!(
        report["slots"][0]["shader"],
        json!({ "outcome": "skipped", "reason": "this piece's rules do not accept it" })
    );
    // The change after a refused one is still tried.
    assert_eq!(site.fake.calls("insert").len(), 3);
}

#[tokio::test]
#[serial]
async fn a_missing_scope_is_a_state_and_stops_the_run() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    site.fake.move_equip_scope.store(false, Ordering::SeqCst);

    let response = site
        .server
        .post(&wear_url(FEMALE_TITAN))
        .json(&wear_payload())
        .await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    let report = wear_report(&response.text());
    assert_eq!(report["status"], "needs_move_equip_scope");
    assert_eq!(
        site.fake.calls("insert").len(),
        1,
        "the first refusal ends the calls"
    );
    let reasons = report["slots"].to_string();
    assert!(reasons.contains("not tried"), "{reasons}");
    assert!(!reasons.contains("\"applied\""), "{reasons}");
}

#[tokio::test]
#[serial]
async fn a_character_in_an_activity_stops_the_run() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    // DestinyCannotPerformActionAtThisLocation, for the first change.
    site.fake
        .refusals
        .lock()
        .expect("refusals lock")
        .insert(DEFAULT_SHADER, 1671);

    let report = wear_report(
        &site
            .server
            .post(&wear_url(FEMALE_TITAN))
            .json(&wear_payload())
            .await
            .text(),
    );
    assert_eq!(report["status"], "character_busy");
    assert_eq!(site.fake.calls("insert").len(), 1);
}

#[tokio::test]
#[serial]
async fn retries_what_bungie_throttles() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    site.fake
        .throttles
        .lock()
        .expect("throttles lock")
        .insert(SHADER, 2);

    let report = wear_report(
        &site
            .server
            .post(&wear_url(FEMALE_TITAN))
            .json(&wear_payload())
            .await
            .text(),
    );
    assert_eq!(report["status"], "done");
    assert_eq!(
        report["slots"][1]["shader"],
        json!({ "outcome": "applied" })
    );
    let sent = site.fake.calls("insert");
    assert_eq!(
        sent.iter()
            .filter(|call| **call == insert_call("i2", 1, SHADER))
            .count(),
        3,
        "two throttled tries, then the one that went through: {sent:?}"
    );

    // Throttled for good: given up after the retries, reported, and the
    // rest goes on.
    site.fake
        .throttles
        .lock()
        .expect("throttles lock")
        .insert(SHADER, 100);
    let report = wear_report(
        &site
            .server
            .post(&wear_url(FEMALE_TITAN))
            .json(&wear_payload())
            .await
            .text(),
    );
    assert_eq!(report["status"], "done");
    assert_eq!(
        report["slots"][1]["shader"]["reason"],
        "Bungie is throttling changes, try again in a moment"
    );
    assert_eq!(report["slots"][4]["shader"]["outcome"], "applied");
}

#[tokio::test]
#[serial]
async fn keeps_a_worn_shader_the_player_could_not_get_back() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    site.fake.helmet_shader_locked.store(true, Ordering::SeqCst);

    let report = wear_report(
        &site
            .server
            .post(&wear_url(FEMALE_TITAN))
            .json(&wear_payload())
            .await
            .text(),
    );
    let shader = &report["slots"][0]["shader"];
    assert_eq!(shader["outcome"], "skipped");
    assert!(
        shader["reason"]
            .as_str()
            .unwrap_or_default()
            .contains("lose it")
    );
    assert!(
        !site
            .fake
            .calls("insert")
            .contains(&insert_call("i1", 2, DEFAULT_SHADER))
    );
}

#[tokio::test]
#[serial]
async fn wearing_refuses_what_it_cannot_do() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;

    let signed_out = site
        .server
        .post(&wear_url(FEMALE_TITAN))
        .json(&wear_payload())
        .await;
    assert_eq!(signed_out.status_code(), 401);

    sign_in(&site).await;
    let stranger = site
        .server
        .post(&wear_url("12345"))
        .json(&wear_payload())
        .await;
    assert_eq!(stranger.status_code(), 404);
    // A Titan outfit on the Hunter.
    let wrong_class = site
        .server
        .post(&wear_url(MALE_HUNTER))
        .json(&wear_payload())
        .await;
    assert_eq!(wrong_class.status_code(), 400);
    let malformed = site
        .server
        .post(&wear_url(FEMALE_TITAN))
        .json(&json!({ "payload": { "v": 2 } }))
        .await;
    assert!(malformed.status_code().is_client_error());
    assert!(site.fake.calls("insert").is_empty());
}
