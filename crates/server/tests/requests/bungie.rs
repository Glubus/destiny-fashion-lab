//! Sign-in with Bungie and the character import, against a local stand-in
//! for bungie.net.

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU16, Ordering},
    },
    time::Duration,
};

use axum::{
    Form, Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header::CACHE_CONTROL, header::COOKIE},
    routing::{get, post},
};
use axum_test::{TestServer, TestServerConfig};
use bungie::limiter::Limiter;
use loco_rs::{
    app::{AppContext, Hooks},
    boot::StartMode,
    environment::Environment,
};
use sea_orm::EntityTrait;
use serde_json::{Value, json};
use serial_test::serial;
use server::app::App;
use wardrobe::outfit_wear_counts;

use crate::fixtures::{
    HUNTER_HELMET_ORNAMENT, REISSUED_ARMS, SHADER, SHARED_HELMET_ORNAMENT, TITAN_ARMS,
    TITAN_ARMS_ORNAMENT, TITAN_EXOTIC_HELMET, TITAN_EXOTIC_HELMET_ORNAMENT, WEAPON, seed_catalog,
    seed_reissue_and_collectibles,
};
use accounts::sessions::{self, ModelExt as _};
use catalog::manifest::definitions::{self, Kind, ModelExt as _};

/// `base64("client-1:secret-1")`.
const BASIC: &str = "Basic Y2xpZW50LTE6c2VjcmV0LTE=";
const API_KEY: &str = "key-1";
const CODE: &str = "good-code";
const MEMBERSHIP: &str = "4611686018400000000";
pub(super) const FEMALE_TITAN: &str = "2305843009000000001";
pub(super) const MALE_HUNTER: &str = "2305843009000000002";

const HELMET_BUCKET: u32 = 3_448_274_439;
const ARMS_BUCKET: u32 = 3_551_918_588;
const LEGS_BUCKET: u32 = 20_886_954;
const KINETIC_BUCKET: u32 = 1_498_876_634;
const ENERGY_BUCKET: u32 = 2_465_295_065;
const VAULT_BUCKET: u32 = 138_197_802;
/// `plugItemHashes` of a socket the loadout leaves as it is.
const NO_PLUG: u32 = 2_166_136_261;
/// Collectibles of two catalog items: the first is acquired, not the second.
const SHARED_ORNAMENT_COLLECTIBLE: u32 = 7001;
const TITAN_HELMET_COLLECTIBLE: u32 = 7002;

/// What the fake Bungie saw and how it behaves.
pub(super) struct Fake {
    /// The application may read the inventories, the vault and the
    /// loadouts; else Bungie sends those components without data.
    pub(super) inventory_scope: AtomicBool,
    /// One line per call, e.g. `token authorization_code` or
    /// `profile access-2 200,205,305`.
    pub(super) calls: Mutex<Vec<String>>,
    /// `expires_in` of the tokens the authorization code gets.
    pub(super) access_ttl: AtomicI64,
    pub(super) refresh_works: AtomicBool,
    /// When not 0, the token endpoint answers a refresh with this HTTP
    /// status (429, 503...) instead of new tokens.
    pub(super) refresh_status: AtomicU16,
    /// The `membership_id` the token endpoint answers: who signs in.
    pub(super) membership: Mutex<String>,
    /// `InsertSocketPlugFree` waits until this is cleared, to keep a run
    /// in flight.
    pub(super) hold_inserts: AtomicBool,
    /// The application may change gear (InsertSocketPlugFree); else Bungie
    /// refuses with `AccessNotPermittedByApplicationScope`.
    pub(super) move_equip_scope: AtomicBool,
    /// Plug hash → how many more times Bungie throttles inserting it.
    pub(super) throttles: Mutex<HashMap<u32, u32>>,
    /// Plug hash → the error code Bungie refuses inserting it with.
    pub(super) refusals: Mutex<HashMap<u32, i32>>,
    /// The profile lists the helmet's worn shader as not unlocked.
    pub(super) helmet_shader_locked: AtomicBool,
    /// The profile also lists unlocked plugs and acquired collectibles
    /// (what `/api/me/owned` reads besides the item instances).
    pub(super) owned_extras: AtomicBool,
    /// Asking for the collectibles (800) fails with a 500.
    pub(super) collectibles_fail: AtomicBool,
    /// When not 0, `EquipLoadout` refuses with this error code.
    pub(super) equip_refusal: AtomicI32,
    /// `SnapshotLoadout` refuses.
    pub(super) snapshot_fails: AtomicBool,
}

impl Fake {
    fn calls(&self, prefix: &str) -> Vec<String> {
        let calls = self.calls.lock().expect("calls lock");
        calls
            .iter()
            .filter(|call| call.starts_with(prefix))
            .cloned()
            .collect()
    }

    fn record(&self, call: String) {
        self.calls.lock().expect("calls lock").push(call);
    }
}

fn envelope(response: &Value) -> Json<Value> {
    Json(json!({
        "Response": response,
        "ErrorCode": 1,
        "ErrorStatus": "Success",
        "Message": "Ok",
    }))
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
}

/// `Ok` when the call carries the API key and a token the fake issued.
fn authorized(headers: &HeaderMap) -> Result<String, StatusCode> {
    let token = header(headers, "authorization")
        .strip_prefix("Bearer ")
        .unwrap_or_default();
    if header(headers, "x-api-key") == API_KEY && token.starts_with("access-") {
        Ok(token.to_owned())
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

async fn token(
    State(fake): State<Arc<Fake>>,
    headers: HeaderMap,
    Form(form): Form<HashMap<String, String>>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let grant = form.get("grant_type").cloned().unwrap_or_default();
    fake.record(format!("token {grant}"));
    let refused = || {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid_grant" })),
        )
    };
    let forced = fake.refresh_status.load(Ordering::SeqCst);
    if grant == "refresh_token" && forced != 0 {
        return Err((
            StatusCode::from_u16(forced).expect("a status"),
            Json(json!({ "error": "try_again" })),
        ));
    }
    if header(&headers, "authorization") != BASIC {
        return Err(refused());
    }
    let (access, refresh, ttl) = match grant.as_str() {
        "authorization_code" if form.get("code").map(String::as_str) == Some(CODE) => (
            "access-1",
            "refresh-1",
            fake.access_ttl.load(Ordering::SeqCst),
        ),
        "refresh_token"
            if fake.refresh_works.load(Ordering::SeqCst)
                && form.get("refresh_token").map(String::as_str) == Some("refresh-1") =>
        {
            ("access-2", "refresh-2", 3600)
        }
        _ => return Err(refused()),
    };
    let membership = fake.membership.lock().expect("membership lock").clone();
    Ok(Json(json!({
        "access_token": access,
        "token_type": "Bearer",
        "expires_in": ttl,
        "refresh_token": refresh,
        "refresh_expires_in": 7_776_000,
        "membership_id": membership,
    })))
}

/// An error envelope, as Bungie answers a refused call (HTTP 200).
fn failure(code: i32, status: &str, throttle_seconds: u32) -> Json<Value> {
    Json(json!({
        "ErrorCode": code,
        "ThrottleSeconds": throttle_seconds,
        "ErrorStatus": status,
        "Message": format!("{status} (fake)"),
        "MessageData": {},
    }))
}

const DEFAULT_SHADER: u32 = 4_248_210_736;
const DEFAULT_ORNAMENT: u32 = 702_981_643;
const HELMET_SHADER_PLUG_SET: u32 = 900;

/// `EquipLoadout`: records the call, then answers as scripted.
async fn equip_loadout(
    State(fake): State<Arc<Fake>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, StatusCode> {
    let token = authorized(&headers)?;
    fake.record(format!(
        "equip {token} {} {} {}",
        body["characterId"].as_str().unwrap_or("?"),
        body["membershipType"],
        body["loadoutIndex"],
    ));
    match fake.equip_refusal.load(Ordering::SeqCst) {
        0 => Ok(envelope(&json!(1))),
        code => Ok(failure(code, "Refused", 0)),
    }
}

/// `SnapshotLoadout`: records the call, then answers as scripted.
async fn snapshot_loadout(
    State(fake): State<Arc<Fake>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, StatusCode> {
    let token = authorized(&headers)?;
    fake.record(format!(
        "snapshot {token} {} {} {} color{} icon{} name{}",
        body["characterId"].as_str().unwrap_or("?"),
        body["membershipType"],
        body["loadoutIndex"],
        body["colorHash"],
        body["iconHash"],
        body["nameHash"],
    ));
    if fake.snapshot_fails.load(Ordering::SeqCst) {
        return Ok(failure(1672, "Refused", 0));
    }
    Ok(envelope(&json!(1)))
}

/// The item definitions the apply tests rely on: sockets as Bungie lists
/// them (see the instance sockets in `profile`).
async fn item_definition(State(fake): State<Arc<Fake>>, Path(hash): Path<u32>) -> Json<Value> {
    fake.record(format!("definition {hash}"));
    let entries = match hash {
        // The exotic helmet: a perk, the ornament socket, the shader socket.
        TITAN_EXOTIC_HELMET => json!([
            { "singleInitialItemHash": 2_805_134_531_u32 },
            { "singleInitialItemHash": DEFAULT_ORNAMENT, "reusablePlugSetHash": 1 },
            { "singleInitialItemHash": DEFAULT_SHADER, "reusablePlugSetHash": HELMET_SHADER_PLUG_SET },
        ]),
        // The gauntlets: the ornament socket, the shader socket; the
        // instance reports only the first.
        TITAN_ARMS => json!([
            { "singleInitialItemHash": DEFAULT_ORNAMENT },
            { "singleInitialItemHash": DEFAULT_SHADER },
        ]),
        WEAPON => json!([{ "singleInitialItemHash": DEFAULT_SHADER }]),
        // A piece with neither socket.
        _ => json!([{ "singleInitialItemHash": 5 }]),
    };
    let tier = if hash == TITAN_EXOTIC_HELMET { 6 } else { 5 };
    Json(json!({
        "Response": {
            "hash": hash, "classType": 0, "inventory": { "tierType": tier },
            "sockets": { "socketEntries": entries },
        },
        "ErrorCode": 1, "ErrorStatus": "Success", "Message": "Ok",
    }))
}

/// `InsertSocketPlugFree`: records the call, then answers as scripted.
async fn insert_plug(
    State(fake): State<Arc<Fake>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, StatusCode> {
    let token = authorized(&headers)?;
    let text = |value: &Value| value.as_str().unwrap_or("?").to_owned();
    let number = |value: &Value| value.as_u64().unwrap_or(u64::MAX);
    let plug = u32::try_from(number(&body["plug"]["plugItemHash"])).unwrap_or_default();
    fake.record(format!(
        "insert {token} {} {} {} {} array{} {plug}",
        text(&body["characterId"]),
        number(&body["membershipType"]),
        text(&body["itemId"]),
        number(&body["plug"]["socketIndex"]),
        number(&body["plug"]["socketArrayType"]),
    ));
    while fake.hold_inserts.load(Ordering::SeqCst) {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    if !fake.move_equip_scope.load(Ordering::SeqCst) {
        return Ok(failure(2108, "AccessNotPermittedByApplicationScope", 0));
    }
    {
        let mut throttles = fake.throttles.lock().expect("throttles lock");
        if let Some(left) = throttles.get_mut(&plug).filter(|left| **left > 0) {
            *left -= 1;
            return Ok(failure(36, "ThrottleLimitExceededMomentarily", 1));
        }
    }
    let refusal = fake
        .refusals
        .lock()
        .expect("refusals lock")
        .get(&plug)
        .copied();
    if let Some(code) = refusal {
        return Ok(failure(code, "Refused", 0));
    }
    Ok(envelope(&json!({ "item": {} })))
}

async fn memberships(
    State(fake): State<Arc<Fake>>,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    let token = authorized(&headers)?;
    fake.record(format!("memberships {token}"));
    Ok(envelope(&json!({
        "destinyMemberships": [
            {
                "membershipType": 1, "membershipId": "111", "displayName": "xbox name",
                "crossSaveOverride": 3,
            },
            {
                "membershipType": 3, "membershipId": "777", "displayName": "steam name",
                "crossSaveOverride": 3,
                "bungieGlobalDisplayName": "Saint", "bungieGlobalDisplayNameCode": 42,
            },
        ],
        "primaryMembershipId": "777",
        "bungieNetUser": { "membershipId": MEMBERSHIP, "displayName": "site name" },
    })))
}

fn worn(hash: u32, bucket: u32, instance: &str) -> Value {
    json!({ "itemHash": hash, "bucketHash": bucket, "itemInstanceId": instance })
}

fn plugs(hashes: &[u32]) -> Value {
    let sockets: Vec<Value> = hashes
        .iter()
        .map(|hash| json!({ "plugHash": hash, "isEnabled": true, "isVisible": true }))
        .collect();
    json!({ "sockets": sockets })
}

/// Components 201, 102 and 206 of the Titan, when asked for: the helmet is
/// worn (`i1`), the gauntlets and the weapon are in the vault, and three of
/// the ten loadout slots are saved.
fn private_components(components: &str, readable: bool) -> Value {
    let asked = |number: &str| components.split(',').any(|c| c == number);
    let withheld = json!({ "privacy": 2 });
    let mut found = serde_json::Map::new();
    if asked("201") {
        found.insert(
            "characterInventories".to_owned(),
            if readable {
                json!({ "data": { FEMALE_TITAN: { "items": [
                    // an energy weapon the catalog does not hold
                    worn(777, ENERGY_BUCKET, "c1"),
                ] } } })
            } else {
                withheld.clone()
            },
        );
    }
    if asked("102") {
        found.insert(
            "profileInventory".to_owned(),
            if readable {
                json!({ "data": { "items": [
                    worn(TITAN_ARMS, VAULT_BUCKET, "v1"),
                    worn(WEAPON, VAULT_BUCKET, "v2"),
                    worn(9001, VAULT_BUCKET, "v3"),
                ] } })
            } else {
                withheld.clone()
            },
        );
    }
    if asked("206") {
        let empty = json!({ "colorHash": 0, "iconHash": 0, "nameHash": 0, "items": [] });
        found.insert(
            "characterLoadouts".to_owned(),
            if readable {
                json!({ "data": { FEMALE_TITAN: { "loadouts": [
                    empty,
                    {
                        "colorHash": 20, "iconHash": 30, "nameHash": 10,
                        "items": [
                            { "itemInstanceId": "i1", "plugItemHashes": [
                                555, TITAN_EXOTIC_HELMET_ORNAMENT, SHADER, NO_PLUG,
                            ] },
                            { "itemInstanceId": "v1", "plugItemHashes": [TITAN_ARMS_ORNAMENT] },
                            { "itemInstanceId": "v2", "plugItemHashes": [NO_PLUG, SHADER] },
                            { "itemInstanceId": "v3", "plugItemHashes": [] },
                            { "itemInstanceId": "c1", "plugItemHashes": [] },
                            { "itemInstanceId": "0", "plugItemHashes": [] },
                        ],
                    },
                    empty,
                    {
                        "colorHash": 21, "iconHash": 31, "nameHash": 99,
                        "items": [{ "itemInstanceId": "v1", "plugItemHashes": [NO_PLUG] }],
                    },
                    { "colorHash": 20, "iconHash": 30, "nameHash": 10,
                      "items": [{ "itemInstanceId": "0", "plugItemHashes": [] }] },
                ] } } })
            } else {
                withheld
            },
        );
    }
    Value::Object(found)
}

async fn profile(
    State(fake): State<Arc<Fake>>,
    Path((kind, id)): Path<(u32, String)>,
    axum::extract::RawQuery(query): axum::extract::RawQuery,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    let token = authorized(&headers)?;
    fake.record(format!(
        "profile {token} {}",
        query.as_deref().unwrap_or_default()
    ));
    if (kind, id.as_str()) != (3, "777") {
        return Err(StatusCode::NOT_FOUND);
    }
    let components = query
        .as_deref()
        .and_then(|q| q.strip_prefix("components="))
        .unwrap_or_default()
        .to_owned();
    let asked = |number: &str| components.split(',').any(|c| c == number);
    if asked("800") && fake.collectibles_fail.load(Ordering::SeqCst) {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    let mut response = json!({
        "characters": { "data": {
            FEMALE_TITAN: {
                "characterId": FEMALE_TITAN, "classType": 0, "genderType": 1, "light": 2010,
                "emblemPath": "/emblems/titan.jpg",
                "emblemBackgroundPath": "/emblems/titan-wide.jpg", "dateLastPlayed": "2026-12-10T20:00:00Z",
            },
            MALE_HUNTER: {
                "characterId": MALE_HUNTER, "classType": 1, "genderType": 0, "light": 1990,
                "emblemPath": "/emblems/hunter.jpg",
                "emblemBackgroundPath": "/emblems/hunter-wide.jpg", "dateLastPlayed": "2026-12-11T20:00:00Z",
            },
        } },
        "characterEquipment": { "data": { FEMALE_TITAN: { "items": [
            worn(TITAN_EXOTIC_HELMET, HELMET_BUCKET, "i1"),
            worn(TITAN_ARMS, ARMS_BUCKET, "i2"),
            worn(9999, LEGS_BUCKET, "i3"),
            worn(WEAPON, KINETIC_BUCKET, "i4"),
        ] } } },
        "itemComponents": { "sockets": { "data": {
            "i1": plugs(&[555, TITAN_EXOTIC_HELMET_ORNAMENT, SHADER]),
            "i2": plugs(&[TITAN_ARMS_ORNAMENT]),
            "i3": plugs(&[]),
            "i4": plugs(&[SHADER]),
        } } },
    });
    if fake.helmet_shader_locked.load(Ordering::SeqCst) {
        // Comes with the sockets (305): the worn shader is not unlocked.
        response["profilePlugSets"] = json!({ "data": { "plugs": {
            HELMET_SHADER_PLUG_SET.to_string(): [{ "plugItemHash": SHADER, "enabled": false }],
        } } });
    }
    if fake.owned_extras.load(Ordering::SeqCst) {
        response["profilePlugSets"] = json!({ "data": { "plugs": {
            "1": [
                { "plugItemHash": TITAN_EXOTIC_HELMET_ORNAMENT, "canInsert": true, "enabled": true },
                { "plugItemHash": SHADER, "canInsert": false, "enabled": false },
            ],
        } } });
        response["characterPlugSets"] = json!({ "data": { FEMALE_TITAN: { "plugs": {} } } });
        if asked("800") {
            response["profileCollectibles"] = json!({ "data": { "collectibles": {
                SHARED_ORNAMENT_COLLECTIBLE.to_string(): { "state": 0 },
                TITAN_HELMET_COLLECTIBLE.to_string(): { "state": 1 },
            } } });
            response["characterCollectibles"] = json!({ "data": {} });
        }
    }
    let private = private_components(&components, fake.inventory_scope.load(Ordering::SeqCst));
    response
        .as_object_mut()
        .expect("an object")
        .extend(private.as_object().cloned().expect("an object"));
    Ok(envelope(&response))
}

pub(super) struct Site {
    pub(super) server: TestServer,
    /// The app behind `server`, to serve on a real port.
    pub(super) router: Router,
    pub(super) ctx: AppContext,
    pub(super) fake: Arc<Fake>,
}

/// Boots the app with a fake Bungie behind `bungie_base_url`; the Bungie
/// credentials are set only when `configured`.
pub(super) async fn site(configured: bool) -> Site {
    let fake = Arc::new(Fake {
        inventory_scope: AtomicBool::new(true),
        calls: Mutex::new(Vec::new()),
        access_ttl: AtomicI64::new(3600),
        refresh_works: AtomicBool::new(true),
        refresh_status: AtomicU16::new(0),
        membership: Mutex::new(MEMBERSHIP.to_owned()),
        hold_inserts: AtomicBool::new(false),
        move_equip_scope: AtomicBool::new(true),
        throttles: Mutex::new(HashMap::new()),
        refusals: Mutex::new(HashMap::new()),
        helmet_shader_locked: AtomicBool::new(false),
        owned_extras: AtomicBool::new(false),
        collectibles_fail: AtomicBool::new(false),
        equip_refusal: AtomicI32::new(0),
        snapshot_fails: AtomicBool::new(false),
    });
    let bungie = Router::new()
        .route("/Platform/App/OAuth/Token/", post(token))
        .route(
            "/Platform/User/GetMembershipsForCurrentUser/",
            get(memberships),
        )
        .route("/Platform/Destiny2/{kind}/Profile/{id}/", get(profile))
        .route(
            "/Platform/Destiny2/Manifest/DestinyInventoryItemDefinition/{hash}/",
            get(item_definition),
        )
        .route(
            "/Platform/Destiny2/Actions/Items/InsertSocketPlugFree/",
            post(insert_plug),
        )
        .route(
            "/Platform/Destiny2/Actions/Loadouts/EquipLoadout/",
            post(equip_loadout),
        )
        .route(
            "/Platform/Destiny2/Actions/Loadouts/SnapshotLoadout/",
            post(snapshot_loadout),
        )
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let base_url = format!("http://{}", listener.local_addr().expect("address"));
    tokio::spawn(async move { axum::serve(listener, bungie).await });

    let mut config = App::load_config(&Environment::Test)
        .await
        .expect("test config");
    let settings = config.settings.as_mut().expect("settings block");
    settings["bungie_base_url"] = json!(base_url);
    // No waiting between changes, and next to none before a retry.
    settings["wear_pacing"] =
        json!({ "pause_ms": 0, "throttle_retries": 3, "throttle_wait_cap_ms": 5 });
    settings["bungie"] = if configured {
        json!({ "api_key": API_KEY, "client_id": "client-1", "client_secret": "secret-1" })
    } else {
        json!({ "api_key": "", "client_id": "", "client_secret": "" })
    };
    let boot = App::boot(StartMode::ServerOnly, &Environment::Test, config)
        .await
        .expect("app boots");
    let router = boot.router.expect("router");
    let server = TestServer::new_with_config(
        router
            .clone()
            .into_make_service_with_connect_info::<SocketAddr>(),
        TestServerConfig {
            save_cookies: true,
            ..Default::default()
        },
    )
    .expect("test server");
    Site {
        server,
        router,
        ctx: boot.app_context,
        fake,
    }
}

/// The `state` parameter of a redirect to Bungie.
fn state_of(location: &str) -> String {
    let query = location.split_once('?').expect("a query").1;
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("state="))
        .expect("a state")
        .to_owned()
}

/// Walks the whole sign-in; returns the session cookie's value.
pub(super) async fn sign_in(site: &Site) -> String {
    let login = site.server.get("/auth/bungie").await;
    let location = login.header("location");
    let state = state_of(location.to_str().expect("ascii"));
    let callback = site
        .server
        .get("/auth/bungie/callback")
        .add_query_params(json!({ "code": CODE, "state": state }))
        .await;
    assert_eq!(callback.status_code(), 302, "{}", callback.text());
    assert_eq!(callback.header("location"), "/");
    callback.cookie("dfl_session").value().to_owned()
}

#[tokio::test]
#[serial]
async fn is_off_until_the_credentials_are_set() {
    let site = site(false).await;

    let me = site.server.get("/api/me").await;
    me.assert_status_ok();
    assert_eq!(
        me.json::<Value>(),
        json!({ "available": false, "signed_in": false })
    );

    let login = site.server.get("/auth/bungie").await;
    assert_eq!(login.status_code(), 503);
    assert!(login.json::<Value>()["error"].is_string());
    for response in [
        site.server.get("/auth/bungie/callback").await,
        site.server.post("/auth/logout").await,
        site.server
            .get(&format!("/api/me/characters/{FEMALE_TITAN}/outfit"))
            .await,
        site.server.get("/api/me/loadouts").await,
    ] {
        assert_eq!(response.status_code(), 503);
    }
    assert!(site.fake.calls("").is_empty());
}

#[tokio::test]
#[serial]
async fn login_sends_the_browser_to_bungie_with_a_state_cookie() {
    let site = site(true).await;

    let login = site.server.get("/auth/bungie").await;
    assert_eq!(login.status_code(), 302);
    let location = login.header("location");
    let location = location.to_str().expect("ascii");
    let state = state_of(location);
    assert!(
        location.contains("/en/OAuth/Authorize?")
            && location.contains("client_id=client-1")
            && location.contains("response_type=code"),
        "{location}"
    );
    assert_eq!(state.len(), 32);

    let cookie = login.cookie("dfl_oauth_state");
    assert_eq!(cookie.value(), state);
    assert_eq!(cookie.http_only(), Some(true));
    assert_eq!(cookie.same_site(), Some(cookie::SameSite::Lax));
    assert_eq!(cookie.secure(), None);
    assert_ne!(
        site.server
            .get("/auth/bungie")
            .await
            .cookie("dfl_oauth_state")
            .value(),
        state,
        "each sign-in draws a new state"
    );
}

#[tokio::test]
#[serial]
async fn callback_refuses_a_state_that_is_not_ours() {
    let site = site(true).await;
    let params = |state: &str| json!({ "code": CODE, "state": state });

    // No sign-in was started.
    let stray = site
        .server
        .get("/auth/bungie/callback")
        .add_query_params(params("abc"))
        .await;
    assert_eq!(stray.status_code(), 400);

    site.server.get("/auth/bungie").await;
    let forged = site
        .server
        .get("/auth/bungie/callback")
        .add_query_params(params("forged"))
        .await;
    assert_eq!(forged.status_code(), 400);

    assert!(
        site.fake.calls("").is_empty(),
        "Bungie was not asked anything"
    );
    assert!(
        sessions::Entity::find()
            .all(&site.ctx.db)
            .await
            .expect("sessions")
            .is_empty()
    );
}

#[tokio::test]
#[serial]
async fn signs_in_and_lists_the_characters() {
    let site = site(true).await;
    let token = sign_in(&site).await;

    // The cookie is the only thing the browser holds; the database keeps
    // its hash, and the Bungie tokens stay on the server.
    let rows = sessions::Entity::find()
        .all(&site.ctx.db)
        .await
        .expect("sessions");
    assert_eq!(rows.len(), 1);
    assert_eq!(token.len(), 64);
    assert_ne!(rows[0].token_hash, token);
    assert_eq!(rows[0].token_hash.len(), 64);
    assert_eq!(rows[0].access_token().as_deref(), Some("access-1"));
    let accounts = accounts::Entity::find()
        .all(&site.ctx.db)
        .await
        .expect("accounts");
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].bungie_id, MEMBERSHIP);
    assert_eq!(accounts[0].destiny_membership_id.as_deref(), Some("777"));

    let me = site.server.get("/api/me").await;
    me.assert_status_ok();
    assert!(!me.text().contains("access-1"));
    assert_eq!(
        me.json::<Value>(),
        json!({
            "available": true,
            "signed_in": true,
            "display_name": "Saint#0042",
            "characters": [
                {
                    "id": MALE_HUNTER, "class": "hunter", "body": "male", "light": 1990,
                    "emblem_path": "/emblems/hunter.jpg",
                    "emblem_background_path": "/emblems/hunter-wide.jpg",
                    "last_played": "2026-12-11T20:00:00Z",
                },
                {
                    "id": FEMALE_TITAN, "class": "titan", "body": "female", "light": 2010,
                    "emblem_path": "/emblems/titan.jpg",
                    "emblem_background_path": "/emblems/titan-wide.jpg",
                    "last_played": "2026-12-10T20:00:00Z",
                },
            ],
        })
    );
    assert_eq!(site.fake.calls("token"), ["token authorization_code"]);
    assert_eq!(site.fake.calls("memberships"), ["memberships access-1"]);
    assert_eq!(
        site.fake.calls("profile"),
        ["profile access-1 components=200"]
    );

    // Signing in again reuses the account.
    sign_in(&site).await;
    assert_eq!(
        accounts::Entity::find()
            .all(&site.ctx.db)
            .await
            .expect("accounts")
            .len(),
        1
    );
}

#[tokio::test]
#[serial]
async fn signed_out_visitors_see_the_sign_in_offer() {
    let site = site(true).await;

    let me = site.server.get("/api/me").await;
    me.assert_status_ok();
    assert_eq!(
        me.json::<Value>(),
        json!({ "available": true, "signed_in": false })
    );
    let outfit = site
        .server
        .get(&format!("/api/me/characters/{FEMALE_TITAN}/outfit"))
        .await;
    assert_eq!(outfit.status_code(), 401);
    let loadouts = site.server.get("/api/me/loadouts").await;
    assert_eq!(loadouts.status_code(), 401);
}

/// Names of the loadouts and the weapon's bucket, as `import_manifest`
/// stores them.
async fn seed_loadout_definitions(site: &Site) {
    let row = |kind, hash, value: &str| definitions::Row {
        kind,
        hash,
        value: value.to_owned(),
    };
    definitions::Model::replace_all(
        &site.ctx.db,
        vec![
            row(Kind::LoadoutName, 10, "PvE"),
            row(Kind::WeaponBucket, WEAPON, &KINETIC_BUCKET.to_string()),
        ],
    )
    .await
    .expect("loadout definitions");
}

/// The look of the Titan's gear: the exotic helmet under its ornament and a
/// shader, the gauntlets under their ornament, the weapon with a shader.
fn titan_look() -> Value {
    json!([
        {
            "slot": "helmet", "hash": TITAN_EXOTIC_HELMET_ORNAMENT, "name": "Frosted Retinue", "icon": "/icons/2001.jpg",
            "shader": { "hash": SHADER, "name": "Iron Battalion", "icon": "/icons/3001.jpg" },
        },
        {
            "slot": "arms", "hash": TITAN_ARMS_ORNAMENT, "name": "Iron Gauntlets Ornament", "icon": "/icons/2003.jpg",
            "shader": null,
        },
        {
            "slot": "weapon", "hash": WEAPON, "name": "Choir of One", "icon": "/icons/4001.jpg",
            "shader": { "hash": SHADER, "name": "Iron Battalion", "icon": "/icons/3001.jpg" },
        },
    ])
}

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

#[tokio::test]
#[serial]
async fn renews_an_expired_access_token() {
    let site = site(true).await;
    site.fake.access_ttl.store(0, Ordering::SeqCst);
    sign_in(&site).await;

    for _ in 0..2 {
        let me = site.server.get("/api/me").await;
        assert_eq!(me.json::<Value>()["signed_in"], true);
    }
    // Renewed once; the second call reuses the new token.
    assert_eq!(
        site.fake.calls("token"),
        ["token authorization_code", "token refresh_token"]
    );
    assert_eq!(
        site.fake.calls("profile"),
        [
            "profile access-2 components=200",
            "profile access-2 components=200"
        ]
    );
    let rows = sessions::Entity::find()
        .all(&site.ctx.db)
        .await
        .expect("sessions");
    assert_eq!(rows[0].access_token().as_deref(), Some("access-2"));
    assert_eq!(rows[0].refresh_token().as_deref(), Some("refresh-2"));
}

#[tokio::test]
#[serial]
async fn a_refused_refresh_ends_the_session() {
    let site = site(true).await;
    site.fake.access_ttl.store(0, Ordering::SeqCst);
    site.fake.refresh_works.store(false, Ordering::SeqCst);
    sign_in(&site).await;

    let me = site.server.get("/api/me").await;
    me.assert_status_ok();
    assert_eq!(
        me.json::<Value>(),
        json!({ "available": true, "signed_in": false })
    );
    assert!(
        me.header("set-cookie")
            .to_str()
            .expect("ascii")
            .contains("Max-Age=0"),
        "the stale cookie is cleared"
    );
    assert!(
        sessions::Entity::find()
            .all(&site.ctx.db)
            .await
            .expect("sessions")
            .is_empty()
    );
    assert!(site.fake.calls("profile").is_empty());
}

#[tokio::test]
#[serial]
async fn a_throttled_or_failing_refresh_keeps_the_session() {
    let site = site(true).await;
    site.fake.access_ttl.store(0, Ordering::SeqCst);
    sign_in(&site).await;

    // Bungie asking to wait or failing is an error of this request, not a
    // revoked refresh token.
    for status in [429, 408, 500, 503] {
        site.fake.refresh_status.store(status, Ordering::SeqCst);
        let me = site.server.get("/api/me").await;
        assert_eq!(me.status_code(), 502, "{status}: {}", me.text());
        assert_eq!(
            sessions::Entity::find()
                .all(&site.ctx.db)
                .await
                .expect("sessions")
                .len(),
            1,
            "{status} ended the session"
        );
    }

    // Bungie back: the same cookie still works.
    site.fake.refresh_status.store(0, Ordering::SeqCst);
    let me = site.server.get("/api/me").await;
    me.assert_status_ok();
    assert_eq!(me.json::<Value>()["signed_in"], true);
    let rows = sessions::Entity::find()
        .all(&site.ctx.db)
        .await
        .expect("sessions");
    assert_eq!(rows[0].refresh_token().as_deref(), Some("refresh-2"));
}

#[tokio::test]
#[serial]
async fn refuses_tokens_without_a_membership_id() {
    let site = site(true).await;
    site.fake
        .membership
        .lock()
        .expect("membership lock")
        .clear();
    let login = site.server.get("/auth/bungie").await;
    let state = state_of(login.header("location").to_str().expect("ascii"));
    let callback = site
        .server
        .get("/auth/bungie/callback")
        .add_query_params(json!({ "code": CODE, "state": state }))
        .await;
    assert_eq!(callback.status_code(), 502, "{}", callback.text());
    assert!(
        accounts::Entity::find()
            .all(&site.ctx.db)
            .await
            .expect("accounts")
            .is_empty()
    );
    assert!(
        sessions::Entity::find()
            .all(&site.ctx.db)
            .await
            .expect("sessions")
            .is_empty()
    );
}

#[tokio::test]
#[serial]
async fn answers_are_private_and_never_stored() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    let private = "private, no-store";
    let cache_control = |response: &axum_test::TestResponse| {
        response
            .header(CACHE_CONTROL)
            .to_str()
            .expect("ascii")
            .to_owned()
    };
    // Signed out too: the answer says who is asking.
    let signed_out = site.server.get("/api/me").await;
    assert_eq!(cache_control(&signed_out), private);

    sign_in(&site).await;
    for url in [
        "/api/me".to_owned(),
        "/api/me/loadouts".to_owned(),
        "/api/me/owned".to_owned(),
        "/api/me/owned?refresh=1".to_owned(),
        format!("/api/me/characters/{FEMALE_TITAN}/outfit"),
    ] {
        let response = site.server.get(&url).await;
        assert_eq!(response.status_code(), 200, "{url}: {}", response.text());
        assert_eq!(cache_control(&response), private, "{url}");
    }
}

#[tokio::test]
#[serial]
async fn limits_the_requests_of_an_account_that_call_bungie() {
    let mut site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    // Three requests and no refill within the test.
    site.ctx
        .shared_store
        .insert(Arc::new(Limiter::new(3, Duration::from_secs(3600))));
    sign_in(&site).await;

    site.server.get("/api/me").await.assert_status_ok();
    site.server.get("/api/me/loadouts").await.assert_status_ok();
    site.server
        .get(&format!("/api/me/characters/{FEMALE_TITAN}/outfit"))
        .await
        .assert_status_ok();
    let reads = site.fake.calls("profile").len();

    for url in [
        "/api/me".to_owned(),
        "/api/me/loadouts".to_owned(),
        "/api/me/owned".to_owned(),
        "/api/me/owned?refresh=1".to_owned(),
        format!("/api/me/characters/{FEMALE_TITAN}/outfit"),
    ] {
        let response = site.server.get(&url).await;
        assert_eq!(response.status_code(), 429, "{url}");
        assert_eq!(response.json::<Value>()["error"], "rate_limited", "{url}");
    }
    let apply = site
        .server
        .post(&wear_url(FEMALE_TITAN))
        .json(&wear_payload())
        .await;
    assert_eq!(apply.status_code(), 429, "{}", apply.text());
    // Refused before Bungie was asked anything.
    assert_eq!(site.fake.calls("profile").len(), reads);
    assert!(site.fake.calls("insert").is_empty());

    // A visitor with no session is not an account to count: still a 401.
    site.server.clear_cookies();
    assert_eq!(site.server.get("/api/me/loadouts").await.status_code(), 401);
}

/// The ids of a run in flight: waits until Bungie got its first change.
pub(super) async fn first_change_sent(site: &Site) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while site.fake.calls("insert").is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the run reached Bungie");
}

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

/// The Titan's outfit to wear. Against what it wears (see `profile`): the
/// helmet's ornament is on and its shader is not asked for, so the default
/// goes back; the gauntlets' ornament is on and a shader is missing; no
/// chest is worn; the legs have no sockets; the weapon asks the default
/// shader.
pub(super) fn wear_payload() -> Value {
    json!({
        "payload": {
            "v": 1, "class": "titan", "body": "female",
            "slots": {
                "helmet": { "item": TITAN_EXOTIC_HELMET, "ornament": TITAN_EXOTIC_HELMET_ORNAMENT },
                "arms": { "item": TITAN_ARMS, "ornament": TITAN_ARMS_ORNAMENT, "shader": SHADER },
                "chest": { "item": 1, "shader": SHADER },
                "legs": { "item": 1, "shader": SHADER },
            },
            "weapon": { "item": WEAPON },
        },
    })
}

fn insert_call(item: &str, socket: u32, plug: u32) -> String {
    format!("insert access-1 {FEMALE_TITAN} 3 {item} {socket} array0 {plug}")
}

pub(super) fn wear_url(character: &str) -> String {
    format!("/api/me/characters/{character}/apply")
}

/// The lines of a streamed wear answer.
pub(super) fn wear_lines(text: &str) -> Vec<Value> {
    text.lines()
        .map(|line| serde_json::from_str(line).expect("a JSON line"))
        .collect()
}

/// A streamed wear answer folded into one report, `{ status, slots }`: the
/// plan's slots with each `part` line put in, every part reduced to
/// `{ outcome, reason }`.
pub(super) fn wear_report(text: &str) -> Value {
    let lines = wear_lines(text);
    let (plan, rest) = lines.split_first().expect("a plan line");
    assert_eq!(plan["event"], "plan", "{plan}");
    let mut slots = plan["slots"].clone();
    let mut status = Value::Null;
    for line in rest {
        match line["event"].as_str() {
            Some("part") => {
                let slot = slots
                    .as_array_mut()
                    .expect("slots")
                    .iter_mut()
                    .find(|slot| slot["slot"] == line["slot"])
                    .expect("a planned slot");
                let part = line["part"].as_str().expect("a part");
                assert_eq!(slot[part]["outcome"], "pending", "{line}");
                slot[part] = json!({ "outcome": line["outcome"] });
                if let Some(reason) = line.get("reason") {
                    slot[part]["reason"] = reason.clone();
                }
            }
            Some("end") => status = line["status"].clone(),
            _ => panic!("unexpected line {line}"),
        }
    }
    for slot in slots.as_array_mut().expect("slots") {
        for part in ["ornament", "shader"] {
            if let Some(part) = slot.get_mut(part).and_then(Value::as_object_mut) {
                part.remove("name");
            }
        }
    }
    json!({ "status": status, "slots": slots })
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

/// Creates an outfit of the signed-in account and returns its code.
async fn share(site: &Site, name: &str, payload: &Value) -> String {
    let created = site
        .server
        .post("/api/outfits")
        .json(&json!({ "name": name, "payload": payload }))
        .await;
    assert_eq!(created.status_code(), 201, "{}", created.text());
    created.json::<Value>()["code"]
        .as_str()
        .expect("code")
        .to_owned()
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

#[tokio::test]
#[serial]
async fn logout_ends_the_session() {
    let mut site = site(true).await;
    let token = sign_in(&site).await;

    let logout = site.server.post("/auth/logout").await;
    assert_eq!(logout.status_code(), 204);
    assert_eq!(logout.cookie("dfl_session").value(), "");
    assert!(
        sessions::Entity::find()
            .all(&site.ctx.db)
            .await
            .expect("sessions")
            .is_empty()
    );

    // The old cookie is worth nothing any more.
    site.server.clear_cookies();
    let me = site
        .server
        .get("/api/me")
        .add_header(COOKIE, format!("dfl_session={token}"))
        .await;
    assert_eq!(me.json::<Value>()["signed_in"], false);
}

/// The catalog of the ownership tests: the usual one, a reissue of the
/// gauntlets and two collectibles.
pub(super) async fn owning_site() -> Site {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    seed_reissue_and_collectibles(
        &site.ctx.db,
        SHARED_ORNAMENT_COLLECTIBLE,
        TITAN_HELMET_COLLECTIBLE,
    )
    .await;
    site.fake.owned_extras.store(true, Ordering::SeqCst);
    sign_in(&site).await;
    site
}

fn profile_reads(site: &Site) -> usize {
    site.fake
        .calls("profile access-1 components=102,201,205,305,800")
        .len()
}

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

fn loadout_url(character: &str, index: usize) -> String {
    format!("/api/me/characters/{character}/loadouts/{index}/apply")
}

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
        .filter(|call| ["equip", "insert", "snapshot"].iter().any(|k| call.starts_with(k)))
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

#[tokio::test]
#[serial]
async fn signing_in_goes_back_to_the_page_that_asked() {
    let mut site = site(true).await;

    let login = site
        .server
        .get("/auth/bungie")
        .add_query_params(json!({ "next": "/o/abc123?loadout=1" }))
        .await;
    let state = state_of(login.header("location").to_str().expect("ascii"));
    let callback = site
        .server
        .get("/auth/bungie/callback")
        .add_query_params(json!({ "code": CODE, "state": state }))
        .await;
    assert_eq!(callback.status_code(), 302, "{}", callback.text());
    assert_eq!(callback.header("location"), "/o/abc123?loadout=1");
    let _ = callback.cookie("dfl_session");

    // Another site's address is not a way back.
    site.server.clear_cookies();
    let login = site
        .server
        .get("/auth/bungie")
        .add_query_params(json!({ "next": "//evil.example/x" }))
        .await;
    let state = state_of(login.header("location").to_str().expect("ascii"));
    let callback = site
        .server
        .get("/auth/bungie/callback")
        .add_query_params(json!({ "code": CODE, "state": state }))
        .await;
    assert_eq!(callback.header("location"), "/");
}
