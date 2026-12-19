//! Runs `import_manifest` against a local stand-in for Bungie's API and CDN.

use std::{
    collections::BTreeMap,
    io::{Cursor, Write},
};

use axum::{Router, body::Bytes, routing::get};
use catalog::manifest::imports::ModelExt as _;
use catalog::{
    items,
    manifest::{definitions, imports},
};
use loco_rs::{boot::run_task, task, testing::prelude::*};
use sea_orm::{ConnectionTrait, Database, DbBackend, EntityTrait, PaginatorTrait, Statement};
use serde_json::{Value, json};
use serial_test::serial;
use server::app::App;

const HELMET_BUCKET: u32 = 3_448_274_439;
/// Above `i32::MAX`: stored under a negative id in the gear database.
const HIGH_HASH: u32 = 4_000_000_000;

fn armor(hash: u32, tier: i32) -> Value {
    json!({
        "hash": hash,
        "displayProperties": { "name": format!("Armor {hash}"), "icon": "/i.jpg" },
        "itemType": 2,
        "classType": 0,
        "inventory": { "bucketTypeHash": HELMET_BUCKET, "tierType": tier },
        "seasonHash": 7,
        "redacted": false,
    })
}

fn plug(hash: u32, category: &str) -> Value {
    json!({
        "hash": hash,
        "displayProperties": { "name": format!("Plug {hash}") },
        "itemType": 19,
        "classType": 3,
        "inventory": { "bucketTypeHash": 0, "tierType": 5 },
        "plug": { "plugCategoryIdentifier": category },
    })
}

fn definitions() -> Value {
    let mut exotic = armor(1001, 6);
    exotic["translationBlock"] = json!({
        "defaultDyes": [
            { "channelHash": 1_367_384_683, "dyeHash": 11 }, // armor cloth
            { "channelHash": 1_667_433_279, "dyeHash": 12 }, // weapon
        ],
        "customDyes": [{ "channelHash": 218_592_586, "dyeHash": 13 }], // armor suit
    });
    exotic["collectibleHash"] = json!(9001);
    let mut ornament = plug(2001, "armor_skins_titan_exotic_head");
    ornament["collectibleHash"] = json!(9002);
    let mut shader = plug(3001, "shader");
    shader["collectibleHash"] = json!(9003);
    shader["translationBlock"] = json!({
        "customDyes": [
            { "channelHash": 662_199_250, "dyeHash": 31 }, // armor plate
            { "channelHash": 1_367_384_683, "dyeHash": 32 }, // armor cloth
            { "channelHash": 218_592_586, "dyeHash": 33 }, // armor suit
        ],
    });
    let mut legendary = armor(HIGH_HASH, 5);
    legendary["collectibleHash"] = json!(9006);
    // What Eververse sells: a bundle (it also holds the raid exotic, whose
    // source stays the raid's) and a Bright Engram.
    let holding = |hash: u32, kind: &str, name: &str, held: &[u32]| {
        json!({
            "hash": hash,
            "displayProperties": { "name": name },
            "itemType": 25,
            "itemTypeDisplayName": kind,
            "preview": { "derivedItemCategories": [
                { "items": held.iter().map(|hash| json!({ "itemHash": hash })).collect::<Vec<_>>() },
            ] },
        })
    };
    let mut redacted = armor(1009, 5);
    redacted["redacted"] = json!(true);
    // A season pass reward: no season hash, a watermark the table does not
    // know and the season's shelved one.
    let mut seasonal = armor(1011, 5);
    seasonal["seasonHash"] = Value::Null;
    seasonal["iconWatermark"] = json!("/unknown.png");
    seasonal["iconWatermarkShelved"] = json!("/wish-shelved.png");
    seasonal["collectibleHash"] = json!(9007);
    let mut weapon = armor(5000, 5);
    weapon["itemType"] = json!(3);
    weapon["collectibleHash"] = json!(9004); // a collectible the manifest lacks
    weapon["translationBlock"] = json!({
        "defaultDyes": [
            { "channelHash": 1_667_433_279, "dyeHash": 12 }, // weapon 1
            { "channelHash": 662_199_250, "dyeHash": 14 },   // armor plate
        ],
    });
    let defs = [
        exotic,
        legendary,
        seasonal,
        holding(7001, "Package", "Polar Wolf Set", &[3001, 1001]),
        holding(
            7002,
            "Bright Engram",
            "Titan Helmet Ornament Decryption",
            &[3001, HIGH_HASH],
        ),
        redacted,
        armor(1010, 5), // no gear asset
        ornament,
        plug(2005, "armor_skins_titan_head"), // asset without geometry
        plug(2006, "v300_armor_skins_titan_head"),
        shader,
        weapon,
    ];
    let map: BTreeMap<String, Value> = defs
        .into_iter()
        .map(|d| (d["hash"].to_string(), d))
        .collect();
    json!(map)
}

fn mesh() -> Value {
    json!({ "gear": ["g.js"], "content": [{ "geometry": ["m.tgxm"], "textures": [] }] })
}

/// The gear asset database, zipped like Bungie's `.content` files.
async fn gear_zip() -> Vec<u8> {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("gear.sqlite");
    let url = format!(
        "sqlite:{}?mode=rwc",
        path.display().to_string().replace('\\', "/")
    );
    let db = Database::connect(url).await.expect("fixture sqlite");
    db.execute_unprepared(
        "CREATE TABLE DestinyGearAssetsDefinition (id INTEGER PRIMARY KEY NOT NULL, json BLOB)",
    )
    .await
    .expect("create table");
    let no_geometry = json!({ "gear": ["g.js"], "content": [{ "geometry": [] }] });
    let shader = json!({ "gear": ["palette.js"], "content": [{ "textures": ["t.bin"] }] });
    let rows = [
        (1001, mesh()),
        (1011, mesh()),
        (i64::from(HIGH_HASH as i32), mesh()),
        (1009, mesh()),
        (2001, mesh()),
        (2005, no_geometry),
        (2006, mesh()),
        (3001, shader),
        (5000, mesh()),
    ];
    for (id, asset) in rows {
        db.execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO DestinyGearAssetsDefinition (id, json) VALUES (?, ?)",
            [id.into(), asset.to_string().into()],
        ))
        .await
        .expect("insert asset");
    }
    db.close().await.expect("close fixture sqlite");

    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(
        "asset_sql_content_test.content",
        zip::write::SimpleFileOptions::default(),
    )
    .expect("zip entry");
    zip.write_all(&std::fs::read(&path).expect("read sqlite"))
        .expect("zip write");
    zip.finish().expect("zip finish").into_inner()
}

/// Serves the manifest, the definitions and the gear zip on a free port.
async fn serve_bungie(version: &str) -> String {
    let manifest = json!({ "Response": {
        "version": version,
        "jsonWorldComponentContentPaths": { "en": {
            "DestinyInventoryItemDefinition": "/defs.json",
            "DestinyCollectibleDefinition": "/collectibles.json",
            "DestinySeasonDefinition": "/seasons.json",
            "DestinyLoadoutNameDefinition": "/loadout-names.json",
        } },
        "mobileGearAssetDataBases": [
            { "version": 1, "path": "/old.content" },
            { "version": 2, "path": "/gear.content" },
        ],
    }});
    let manifest = Bytes::from(manifest.to_string());
    let defs = Bytes::from(definitions().to_string());
    let gear = Bytes::from(gear_zip().await);
    let collectibles = Bytes::from(
        json!({
            "9001": { "hash": 9001, "sourceString": "Source: Raid \"Vault of Glass\" \n" },
            "9002": { "hash": 9002, "sourceString": "Source: " },
            "9003": { "hash": 9003, "sourceString": "Eververse" },
            "9005": { "hash": 9005 },
            "9006": { "hash": 9006, "sourceString": "Source: Eververse" },
            "9007": { "hash": 9007, "sourceString": "Source: Season Pass Reward" },
        })
        .to_string(),
    );
    let seasons = Bytes::from(
        json!({
            "7": { "hash": 7, "seasonNumber": 22, "displayProperties": { "name": "Season of the Witch" } },
            "8": { "hash": 8, "seasonNumber": 23, "displayProperties": { "name": "Season of the Wish" } },
        })
        .to_string(),
    );
    let watermarks = Bytes::from(json!({ "/wish-shelved.png": 23 }).to_string());
    let names = Bytes::from(
        json!({
            "10": { "name": "Alpha", "hash": 10 },
            "11": { "name": "", "hash": 11 },
        })
        .to_string(),
    );
    // Linear tints: 0.6 encodes to 203 (`cb`) in sRGB.
    let dye = |hash: u32, primary: [f64; 3], secondary: [f64; 3]| {
        json!({
            "investment_hash": hash,
            "slot_type_index": 0,
            "material_properties": {
                "primary_albedo_tint": [primary[0], primary[1], primary[2], 1.0],
                "secondary_albedo_tint": [secondary[0], secondary[1], secondary[2], 1.0],
            },
        })
    };
    let red = [0.6, 0.0, 0.0];
    let black = [0.0, 0.0, 0.0];
    let palette_gear = Bytes::from(
        json!({ "custom_dyes": [
            dye(31, red, black),
            dye(32, black, red),
            dye(33, red, black),
        ] })
        .to_string(),
    );
    let app = Router::new()
        .route(
            "/collectibles.json",
            get(move || async move { collectibles }),
        )
        .route("/loadout-names.json", get(move || async move { names }))
        .route("/seasons.json", get(move || async move { seasons }))
        .route("/watermarks.json", get(move || async move { watermarks }))
        .route(
            "/Platform/Destiny2/Manifest/",
            get(move || async move { manifest }),
        )
        .route("/defs.json", get(move || async move { defs }))
        .route("/gear.content", get(move || async move { gear }))
        .route(
            "/common/destiny2_content/geometry/gear/palette.js",
            get(move || async move { palette_gear }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("local addr");
    tokio::spawn(async move { axum::serve(listener, app).await });
    format!("http://{addr}")
}

#[tokio::test]
#[serial]
async fn imports_the_catalog_once_per_version() {
    let boot = boot_test::<App>().await.expect("boot");
    let mut ctx = boot.app_context.clone();
    let bungie = serve_bungie("v1").await;
    let settings = ctx.config.settings.as_mut().expect("test settings");
    settings["season_watermarks_url"] = json!(format!("{bungie}/watermarks.json"));
    settings["bungie_base_url"] = json!(bungie);
    let name = "import_manifest".to_string();
    let vars = task::Vars::default();
    let import = || run_task::<App>(&ctx, Some(&name), &vars);

    import().await.expect("first import");

    let mut catalog = items::Entity::find().all(&ctx.db).await.expect("items");
    catalog.sort_by_key(|i| i.hash);
    let kept: Vec<(i64, &str, bool)> = catalog
        .iter()
        .map(|i| (i.hash, i.kind.as_str(), i.exotic))
        .collect();
    assert_eq!(
        kept,
        [
            (1001, "armor", true),
            (1011, "armor", false),
            (2001, "ornament", true),
            (3001, "shader", false),
            (5000, "weapon", false),
            (i64::from(HIGH_HASH), "armor", false),
        ]
    );
    assert_eq!(catalog[0].class.as_deref(), Some("titan"));
    assert_eq!(catalog[0].slot.as_deref(), Some("helmet"));
    // The season number: the season hash's, else the watermark's.
    assert_eq!(catalog[0].season, Some(22));
    assert_eq!(catalog[1].season, Some(23));
    assert_eq!(catalog[0].asset, mesh());
    assert_eq!(catalog[0].dye_slots, json!({ "11": 1, "13": 2 }));
    // The collectible's source, cleaned: prefix and padding gone, an empty
    // one and a missing collectible leave none. Eververse's says the bundle
    // holding the item, else the Bright Engrams.
    let sources: Vec<Option<&str>> = catalog.iter().map(|i| i.source.as_deref()).collect();
    assert_eq!(
        sources,
        [
            Some("Raid \"Vault of Glass\""),
            Some("Season Pass Reward (Season of the Wish)"),
            None,
            Some("Eververse (Polar Wolf Set)"),
            None,
            Some("Eververse (Bright Engrams)"),
        ]
    );
    assert_eq!(catalog[4].class, None);
    assert_eq!(catalog[4].dye_slots, json!({ "12": 0 }));
    // The shader's colors and palette come from its gear file (no icon);
    // what is not a shader has none.
    assert_eq!(catalog[3].colors.as_deref(), Some(r#"["red","black"]"#));
    let palette: Value = serde_json::from_str(catalog[3].palette.as_deref().expect("palette"))
        .expect("palette JSON");
    assert_eq!(palette["plate"], json!(["#cb0000", "#000000"]));
    assert_eq!(palette["cloth"], json!(["#000000", "#cb0000"]));
    assert_eq!(catalog[0].colors, None);

    let record = imports::Model::latest(&ctx.db, dfl_types::game::Game::Destiny2)
        .await
        .expect("latest")
        .expect("an import");
    assert_eq!(record.version, "v1");
    assert_eq!((record.armor, record.ornaments, record.shaders), (3, 1, 1));

    // The loadout names and the bucket of the weapon.
    let mut definitions: Vec<(String, i64, String)> = definitions::Entity::find()
        .all(&ctx.db)
        .await
        .expect("definitions")
        .into_iter()
        .map(|d| (d.kind, d.hash, d.value))
        .collect();
    definitions.sort();
    assert_eq!(
        definitions,
        [
            ("loadout_name".to_owned(), 10, "Alpha".to_owned()),
            ("weapon_bucket".to_owned(), 5000, HELMET_BUCKET.to_string()),
        ]
    );

    // Same version: nothing to do.
    import().await.expect("second import");
    let imports = imports::Entity::find().count(&ctx.db).await.expect("count");
    assert_eq!(imports, 1);

    // Same version but the definitions are missing (a catalog imported
    // before they existed): imported again.
    definitions::Entity::delete_many()
        .exec(&ctx.db)
        .await
        .expect("no definitions");
    import().await.expect("import for the definitions");
    assert_eq!(
        definitions::Entity::find()
            .count(&ctx.db)
            .await
            .expect("count"),
        2
    );

    // `force:true`: imported again, still one record for the version.
    let force = task::Vars::from_cli_args(vec![("force".to_string(), "true".to_string())]);
    items::Entity::delete_many()
        .exec(&ctx.db)
        .await
        .expect("empty catalog");
    run_task::<App>(&ctx, Some(&name), &force)
        .await
        .expect("forced import");
    assert_eq!(
        items::Entity::find().count(&ctx.db).await.expect("count"),
        6
    );
    let imports = imports::Entity::find().count(&ctx.db).await.expect("count");
    assert_eq!(imports, 1);
}
