//! Runs `import_d1_manifest` against a local stand-in for Bungie's Destiny 1
//! API and CDN.

use std::io::{Cursor, Write};

use axum::{Router, body::Bytes, http::HeaderMap, routing::get};
use catalog::items;
use catalog::{
    items::{Entry, Kind},
    manifest::{
        imports::{self, ModelExt as _},
        placement::Placement,
    },
};
use dfl_types::game::Game;
use loco_rs::{boot::run_task, task, testing::prelude::*};
use sea_orm::{
    ColumnTrait, ConnectionTrait, Database, DbBackend, EntityTrait, PaginatorTrait, QueryFilter,
    Statement,
};
use serde_json::{Value, json};
use serial_test::serial;
use server::app::App;

const API_KEY: &str = "test-key";
/// Spliced Cosmoclast Helm; a Destiny 2 item shares its hash below.
const HELM: u32 = 3_138_343_136;
const SHADER: u32 = 2_561_402_280;
/// Neither armor nor a shader: left out.
const GHOST: u32 = 7;
const SOURCE: u32 = 4_160_622_434;
const HELMET_BUCKET: u32 = 3_448_274_439;
const SHADER_BUCKET: u32 = 2_973_005_342;
const PLATE: u32 = 662_199_250;
const CLOTH: u32 = 1_367_384_683;
const SUIT: u32 = 218_592_586;

/// A `SQLite` database of `(id, json)` tables, zipped like Bungie's
/// `.content` files.
async fn content_zip(tables: &[(&str, Vec<(u32, Value)>)]) -> Vec<u8> {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("content.sqlite");
    let url = format!(
        "sqlite:{}?mode=rwc",
        path.display().to_string().replace('\\', "/")
    );
    let db = Database::connect(url).await.expect("fixture sqlite");
    for (table, rows) in tables {
        db.execute_unprepared(&format!(
            "CREATE TABLE {table} (id INTEGER PRIMARY KEY NOT NULL, json BLOB)"
        ))
        .await
        .expect("create table");
        for (hash, value) in rows {
            // Ids are the hashes stored as signed 32-bit integers.
            db.execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                format!("INSERT INTO {table} (id, json) VALUES (?, ?)"),
                [hash.cast_signed().into(), value.to_string().into()],
            ))
            .await
            .expect("insert row");
        }
    }
    db.close().await.expect("close fixture sqlite");

    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("content.content", zip::write::SimpleFileOptions::default())
        .expect("zip entry");
    zip.write_all(&std::fs::read(&path).expect("read sqlite"))
        .expect("zip write");
    zip.finish().expect("zip finish").into_inner()
}

fn world_tables() -> Vec<(&'static str, Vec<(u32, Value)>)> {
    let dyes = |dyes: &[(u32, u32)]| -> Vec<Value> {
        dyes.iter()
            .map(|(channel, dye)| json!({ "channelHash": channel, "dyeHash": dye }))
            .collect()
    };
    let helm = json!({
        "itemHash": HELM,
        "itemName": "Spliced Cosmoclast Helm",
        "icon": "/common/destiny_content/icons/helm.jpg",
        "itemType": 2,
        "classType": 0,
        "tierType": 5,
        "bucketTypeHash": HELMET_BUCKET,
        "equippingBlock": { "defaultDyes": dyes(&[(PLATE, 11), (CLOTH, 12), (SUIT, 13)]) },
        "sourceHashes": [SOURCE],
    });
    let shader = json!({
        "itemHash": SHADER,
        "itemName": "Sulfur Burnish",
        "itemType": 0,
        "classType": 3,
        "bucketTypeHash": SHADER_BUCKET,
        "equippingBlock": { "customDyes": dyes(&[(PLATE, 31), (CLOTH, 32), (SUIT, 33)]) },
    });
    let ghost = json!({
        "itemHash": GHOST, "itemName": "Ghost Shell", "itemType": 2,
        "classType": 3, "bucketTypeHash": 4_023_194_814_u32,
    });
    vec![
        (
            "DestinyInventoryItemDefinition",
            vec![(HELM, helm), (SHADER, shader), (GHOST, ghost)],
        ),
        (
            "DestinyRewardSourceDefinition",
            vec![(
                SOURCE,
                json!({ "hash": SOURCE, "sourceName": "Rise of Iron" }),
            )],
        ),
    ]
}

fn mesh() -> Value {
    json!({ "gear": ["helm.js"], "content": [{ "geometry": ["m.tgxm"], "textures": [] }] })
}

fn gear_tables() -> Vec<(&'static str, Vec<(u32, Value)>)> {
    let shader = json!({ "gear": ["palette.js"], "content": [] });
    vec![(
        "DestinyGearAssetsDefinition",
        vec![(HELM, mesh()), (SHADER, shader), (GHOST, mesh())],
    )]
}

/// A Destiny 1 gear file: its dyes carry two colors, not Destiny 2's tints.
fn palette_gear() -> Value {
    // Linear colors: 0.6 encodes to 203 (`cb`) in sRGB.
    let dye = |hash: u32, slot: u8, primary: [f64; 3], secondary: [f64; 3]| {
        json!({
            "investment_hash": hash,
            "slot_type_index": slot,
            "material_properties": {
                "primary_color": [primary[0], primary[1], primary[2], 1.0],
                "secondary_color": [secondary[0], secondary[1], secondary[2], 1.0],
                "detail_transform": [1.0, 1.0, 0.0, 0.0],
            },
        })
    };
    let red = [0.6, 0.0, 0.0];
    let black = [0.0, 0.0, 0.0];
    json!({ "custom_dyes": [
        dye(31, 0, red, black),
        dye(32, 1, black, red),
        dye(33, 2, red, black),
    ] })
}

/// Serves the Destiny 1 manifest (to a caller with the API key alone), its
/// databases and the shader's gear file on a free port.
async fn serve_bungie(version: &str) -> String {
    let manifest = Bytes::from(
        json!({
            "Response": {
                "version": version,
                "mobileWorldContentPaths": { "en": "/world.content" },
                "mobileGearAssetDataBases": [
                    { "version": 0, "path": "/stubs.content" },
                    { "version": 1, "path": "/gear.content" },
                ],
            },
            "ErrorCode": 1,
            "ErrorStatus": "Success",
        })
        .to_string(),
    );
    let refused = Bytes::from(
        json!({ "ErrorCode": 2102, "ErrorStatus": "ApiKeyMissingFromRequest" }).to_string(),
    );
    let world = Bytes::from(content_zip(&world_tables()).await);
    let gear = Bytes::from(content_zip(&gear_tables()).await);
    let palette = Bytes::from(palette_gear().to_string());
    let app = Router::new()
        .route(
            "/d1/Platform/Destiny/Manifest/",
            get(move |headers: HeaderMap| async move {
                if headers.get("X-API-Key").is_some_and(|key| key == API_KEY) {
                    manifest
                } else {
                    refused
                }
            }),
        )
        .route("/world.content", get(move || async move { world }))
        .route("/gear.content", get(move || async move { gear }))
        .route(
            "/common/destiny_content/geometry/gear/palette.js",
            get(move || async move { palette }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("local addr");
    tokio::spawn(async move { axum::serve(listener, app).await });
    format!("http://{addr}")
}

/// A Destiny 2 helmet under the Destiny 1 helm's hash.
fn destiny2_helmet() -> Entry {
    Entry {
        game: Game::Destiny2,
        hash: HELM,
        placement: Placement {
            kind: Kind::Armor,
            class: Some(dfl_types::guardian::Class::Hunter),
            slot: Some(catalog::items::Slot::Helmet),
            exotic: false,
        },
        name: "Destiny 2 Mask".to_owned(),
        icon: None,
        season: None,
        collectible_hash: None,
        source: None,
        asset: mesh(),
        dye_slots: [(1, 0)].into(),
    }
}

#[tokio::test]
#[serial]
async fn imports_destiny1_armor_and_shaders_beside_the_destiny2_catalog() {
    let boot = boot_test::<App>().await.expect("boot");
    let mut ctx = boot.app_context.clone();
    imports::Model::import(&ctx.db, Game::Destiny2, "d2-v1", vec![destiny2_helmet()])
        .await
        .expect("Destiny 2 catalog");
    let bungie = serve_bungie("d1-v1").await;
    let settings = ctx.config.settings.as_mut().expect("test settings");
    settings["bungie_base_url"] = json!(bungie);
    settings["bungie"]["api_key"] = json!("");
    let name = "import_d1_manifest".to_string();
    let vars = task::Vars::default();

    // Bungie gives the Destiny 1 manifest to a caller with a key only.
    assert!(run_task::<App>(&ctx, Some(&name), &vars).await.is_err());
    let settings = ctx.config.settings.as_mut().expect("test settings");
    settings["bungie"]["api_key"] = json!("wrong");
    assert!(run_task::<App>(&ctx, Some(&name), &vars).await.is_err());
    let settings = ctx.config.settings.as_mut().expect("test settings");
    settings["bungie"]["api_key"] = json!(API_KEY);
    run_task::<App>(&ctx, Some(&name), &vars)
        .await
        .expect("import");

    let mut catalog = items::Entity::find().all(&ctx.db).await.expect("items");
    catalog.sort_by_key(|item| (item.game.clone(), item.hash));
    let kept: Vec<(&str, i64, &str, &str)> = catalog
        .iter()
        .map(|item| {
            (
                item.game.as_str(),
                item.hash,
                item.kind.as_str(),
                item.name.as_str(),
            )
        })
        .collect();
    assert_eq!(
        kept,
        [
            ("destiny1", i64::from(SHADER), "shader", "Sulfur Burnish"),
            (
                "destiny1",
                i64::from(HELM),
                "armor",
                "Spliced Cosmoclast Helm"
            ),
            ("destiny2", i64::from(HELM), "armor", "Destiny 2 Mask"),
        ]
    );
    let helm = &catalog[1];
    assert_eq!(helm.class.as_deref(), Some("titan"));
    assert_eq!(helm.slot.as_deref(), Some("helmet"));
    assert_eq!(helm.source.as_deref(), Some("Rise of Iron"));
    assert_eq!(helm.asset, mesh());
    assert_eq!(helm.dye_slots, json!({ "11": 0, "12": 1, "13": 2 }));
    // The shader's palette comes from its Destiny 1 gear file.
    let shader = &catalog[0];
    let palette: Value =
        serde_json::from_str(shader.palette.as_deref().expect("palette")).expect("palette JSON");
    assert_eq!(palette["plate"], json!(["#cb0000", "#000000"]));
    assert_eq!(palette["cloth"], json!(["#000000", "#cb0000"]));

    let latest = |game| imports::Model::latest(&ctx.db, game);
    let record = latest(Game::Destiny1)
        .await
        .expect("latest")
        .expect("a Destiny 1 import");
    assert_eq!(record.version, "d1-v1");
    assert_eq!((record.armor, record.ornaments, record.shaders), (1, 0, 1));
    let record = latest(Game::Destiny2)
        .await
        .expect("latest")
        .expect("the Destiny 2 import");
    assert_eq!(record.version, "d2-v1");

    // Same version: nothing to do.
    run_task::<App>(&ctx, Some(&name), &vars)
        .await
        .expect("second import");
    let imports = imports::Entity::find()
        .filter(imports::Column::Game.eq("destiny1"))
        .count(&ctx.db)
        .await
        .expect("count");
    assert_eq!(imports, 1);
}
