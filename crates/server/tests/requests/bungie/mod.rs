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

mod loadout_save;
mod loadouts;
mod owned;
mod sign_in;
mod tokens;
mod wear;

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

fn loadout_url(character: &str, index: usize) -> String {
    format!("/api/me/characters/{character}/loadouts/{index}/apply")
}
