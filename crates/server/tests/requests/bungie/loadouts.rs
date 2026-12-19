//! The characters, their saved loadouts and the import of what they wear.

use super::*;

#[tokio::test]
#[serial]
async fn lists_the_saved_loadouts_of_every_character() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    seed_loadout_definitions(&site).await;
    sign_in(&site).await;

    let response = site.server.get("/api/me/loadouts").await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    let overview = response.json::<Value>();
    let titan_payload = |slots: Value, weapon: Value| {
        let mut payload = json!({ "v": 1, "class": "titan", "body": "female", "slots": slots });
        if !weapon.is_null() {
            payload["weapon"] = weapon;
        }
        payload
    };
    assert_eq!(
        overview,
        json!({
            "status": "ready",
            "characters": [
                {
                    // Most recently played first; it wears and saves nothing.
                    "id": MALE_HUNTER, "class": "hunter", "body": "male", "light": 1990,
                    "emblem_path": "/emblems/hunter.jpg",
                    "emblem_background_path": "/emblems/hunter-wide.jpg",
                    "last_played": "2026-12-11T20:00:00Z",
                    "equipped": {
                        "payload": { "v": 1, "class": "hunter", "body": "male", "slots": {} },
                        "skipped": [],
                        "look": [],
                    },
                    "loadouts": [],
                },
                {
                    "id": FEMALE_TITAN, "class": "titan", "body": "female", "light": 2010,
                    "emblem_path": "/emblems/titan.jpg",
                    "emblem_background_path": "/emblems/titan-wide.jpg",
                    "last_played": "2026-12-10T20:00:00Z",
                    "equipped": {
                        "payload": titan_payload(
                            json!({
                                "helmet": {
                                    "item": TITAN_EXOTIC_HELMET,
                                    "ornament": TITAN_EXOTIC_HELMET_ORNAMENT,
                                    "shader": SHADER,
                                },
                                "arms": { "item": TITAN_ARMS, "ornament": TITAN_ARMS_ORNAMENT },
                            }),
                            json!({ "item": WEAPON, "shader": SHADER }),
                        ),
                        "skipped": ["Leg armor: this armor is not in the catalog"],
                        "look": titan_look(),
                    },
                    "loadouts": [
                        {
                            "index": 1,
                            "name": "PvE",
                            // worn gear with its plugs, and vault items
                            "payload": titan_payload(
                                json!({
                                    "helmet": {
                                        "item": TITAN_EXOTIC_HELMET,
                                        "ornament": TITAN_EXOTIC_HELMET_ORNAMENT,
                                        "shader": SHADER,
                                    },
                                    "arms": { "item": TITAN_ARMS, "ornament": TITAN_ARMS_ORNAMENT },
                                }),
                                json!({ "item": WEAPON, "shader": SHADER }),
                            ),
                            "skipped": [],
                            "look": titan_look(),
                        },
                        {
                            // Definitions the manifest does not have: named by slot.
                            "index": 3,
                            "name": "Loadout 4",
                            "payload": titan_payload(
                                json!({ "arms": { "item": TITAN_ARMS } }),
                                Value::Null,
                            ),
                            "skipped": [],
                            "look": [{
                                "slot": "arms", "hash": TITAN_ARMS, "name": "Plate Gauntlets",
                                "icon": "/icons/1004.jpg", "shader": null,
                            }],
                        },
                    ],
                },
            ],
        })
    );
    // What each character wears, and the loadouts, asked for apart.
    let mut calls = site.fake.calls("profile");
    calls.sort();
    assert_eq!(
        calls,
        [
            "profile access-1 components=102,200,201,205,206",
            "profile access-1 components=200,205,305",
        ]
    );

    // A loadout's payload is one the API accepts.
    let payload = &overview["characters"][1]["loadouts"][0]["payload"];
    let saved = site
        .server
        .post("/api/outfits")
        .json(&json!({ "name": "PvE", "payload": payload }))
        .await;
    assert_eq!(saved.status_code(), 201, "{}", saved.text());

    // The route of one character's loadouts is gone.
    let old = site
        .server
        .get(&format!("/api/me/characters/{FEMALE_TITAN}/loadouts"))
        .await;
    assert_eq!(old.status_code(), 404);
}

#[tokio::test]
#[serial]
async fn says_when_bungie_withholds_the_loadouts() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    site.fake.inventory_scope.store(false, Ordering::SeqCst);

    let response = site.server.get("/api/me/loadouts").await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    let overview = response.json::<Value>();
    assert_eq!(overview["status"], "needs_inventory_scope");
    // The characters still come with what they wear.
    let characters = overview["characters"].as_array().expect("characters");
    assert_eq!(characters.len(), 2);
    assert_eq!(characters[1]["equipped"]["look"], titan_look());
    for character in characters {
        assert_eq!(character["loadouts"], json!([]));
    }
}

#[tokio::test]
#[serial]
async fn imports_the_outfit_a_character_wears() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    let response = site
        .server
        .get(&format!("/api/me/characters/{FEMALE_TITAN}/outfit"))
        .await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    let imported: Value = response.json();
    assert_eq!(
        imported["payload"],
        json!({
            "v": 1,
            "class": "titan",
            "body": "female",
            "slots": {
                "helmet": {
                    "item": TITAN_EXOTIC_HELMET,
                    "ornament": TITAN_EXOTIC_HELMET_ORNAMENT,
                    "shader": SHADER,
                },
                "arms": { "item": TITAN_ARMS, "ornament": TITAN_ARMS_ORNAMENT },
            },
            "weapon": { "item": WEAPON, "shader": SHADER },
        })
    );
    let skipped = imported["skipped"].as_array().expect("skipped list");
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert!(
        skipped[0]
            .as_str()
            .is_some_and(|s| s.starts_with("Leg armor: ")),
        "{skipped:?}"
    );
    assert_eq!(
        site.fake.calls("profile"),
        ["profile access-1 components=200,205,305"]
    );

    // The imported outfit is one the API accepts.
    let saved = site
        .server
        .post("/api/outfits")
        .json(&json!({ "name": "Imported", "payload": imported["payload"] }))
        .await;
    assert_eq!(saved.status_code(), 201, "{}", saved.text());

    let other = site
        .server
        .get(&format!("/api/me/characters/{MALE_HUNTER}/outfit"))
        .await;
    other.assert_status_ok();
    assert_eq!(other.json::<Value>()["payload"]["class"], "hunter");
    let unknown = site.server.get("/api/me/characters/42/outfit").await;
    assert_eq!(unknown.status_code(), 404);
}
