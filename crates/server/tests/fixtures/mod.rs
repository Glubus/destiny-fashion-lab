//! A small catalog for request tests.

use catalog::{
    items::{Entry, Kind, Slot},
    manifest::imports::{self, ModelExt as _},
    manifest::placement::Placement,
};
use dfl_types::{game::Game, guardian::Class, outfit};
use sea_orm::DatabaseConnection;
use serde_json::json;

pub const TITAN_EXOTIC_HELMET: u32 = 1001;
pub const TITAN_HELMET: u32 = 1002;
pub const HUNTER_HELMET: u32 = 1003;
pub const TITAN_ARMS: u32 = 1004;
pub const TITAN_EXOTIC_HELMET_ORNAMENT: u32 = 2001;
pub const SHARED_HELMET_ORNAMENT: u32 = 2002;
pub const TITAN_ARMS_ORNAMENT: u32 = 2003;
pub const HUNTER_HELMET_ORNAMENT: u32 = 2004;
pub const SHADER: u32 = 3001;
pub const WEAPON: u32 = 4001;
/// A newer copy of `TITAN_ARMS`: same name, class, slot and geometry.
pub const REISSUED_ARMS: u32 = 1005;

/// Where the exotic helmet comes from.
pub const EXOTIC_HELMET_SOURCE: &str = "Raid: Vault of Glass";

fn entry(
    hash: u32,
    name: &str,
    kind: Kind,
    class: Option<Class>,
    slot: Option<Slot>,
    exotic: bool,
) -> Entry {
    Entry {
        game: Game::Destiny2,
        hash,
        placement: Placement {
            kind,
            class,
            slot,
            exotic,
        },
        name: name.to_owned(),
        icon: Some(format!("/icons/{hash}.jpg")),
        season: None,
        collectible_hash: None,
        source: (hash == TITAN_EXOTIC_HELMET).then(|| EXOTIC_HELMET_SOURCE.to_owned()),
        asset: json!({ "gear": [format!("{hash}.js")], "content": [] }),
        dye_slots: [(hash + 10_000, 0)].into(),
    }
}

pub async fn seed_catalog(db: &DatabaseConnection) {
    use Kind::{Armor, Ornament, Shader, Weapon};
    let titan = Some(Class::Titan);
    let hunter = Some(Class::Hunter);
    let helmet = Some(Slot::Helmet);
    let arms = Some(Slot::Arms);
    let entries = vec![
        entry(
            TITAN_EXOTIC_HELMET,
            "Helm of Saint-14",
            Armor,
            titan,
            helmet,
            true,
        ),
        entry(TITAN_HELMET, "Iron Will Helm", Armor, titan, helmet, false),
        entry(HUNTER_HELMET, "Wing Hood", Armor, hunter, helmet, false),
        entry(TITAN_ARMS, "Plate Gauntlets", Armor, titan, arms, false),
        entry(
            TITAN_EXOTIC_HELMET_ORNAMENT,
            "Frosted Retinue",
            Ornament,
            titan,
            helmet,
            true,
        ),
        entry(
            SHARED_HELMET_ORNAMENT,
            "Glacial Crown",
            Ornament,
            None,
            helmet,
            false,
        ),
        entry(
            TITAN_ARMS_ORNAMENT,
            "Iron Gauntlets Ornament",
            Ornament,
            titan,
            arms,
            false,
        ),
        entry(
            HUNTER_HELMET_ORNAMENT,
            "Hunter Hood Ornament",
            Ornament,
            hunter,
            helmet,
            false,
        ),
        entry(SHADER, "Iron Battalion", Shader, None, None, false),
        entry(WEAPON, "Choir of One", Weapon, None, None, true),
    ];
    imports::Model::import(db, Game::Destiny2, "fixture", entries)
        .await
        .expect("fixture catalog imports");
}

/// What the Destiny 1 helmet seeded by `seed_destiny1` is called.
pub const DESTINY1_HELMET_NAME: &str = "Spliced Cosmoclast Helm";

/// A Destiny 1 titan helmet and armor shader, under the hashes of
/// `TITAN_EXOTIC_HELMET` and `SHADER`: each game keeps its own.
pub async fn seed_destiny1(db: &DatabaseConnection) {
    let destiny1 = |entry: Entry| Entry {
        game: Game::Destiny1,
        ..entry
    };
    let entries = vec![
        destiny1(entry(
            TITAN_EXOTIC_HELMET,
            DESTINY1_HELMET_NAME,
            Kind::Armor,
            Some(Class::Titan),
            Some(Slot::Helmet),
            false,
        )),
        destiny1(entry(
            SHADER,
            "Sulfur Burnish",
            Kind::Shader,
            None,
            None,
            false,
        )),
    ];
    imports::Model::import(db, Game::Destiny1, "fixture-d1", entries)
        .await
        .expect("Destiny 1 catalog imports");
}

/// What the default weapon is called in `seed_default_outfit`.
pub const DEFAULT_WEAPON_NAME: &str = "Default weapon";

/// What `seed_default_outfit` calls the piece the editor shows in an empty
/// `slot` of `class`.
pub fn default_piece_name(class: outfit::Class, slot: outfit::Slot) -> String {
    format!("Default {} {}", class.as_str(), slot.label())
}

/// The pieces the editor shows in an empty slot, for every class, and its
/// weapon: what a visitor sees before choosing anything. Named after the
/// class and the slot, so a hash shown where a name belongs is a lookup that
/// failed.
pub async fn seed_default_outfit(db: &DatabaseConnection) {
    let mut entries = vec![entry(
        outfit::DEFAULT_WEAPON,
        DEFAULT_WEAPON_NAME,
        Kind::Weapon,
        None,
        None,
        true,
    )];
    for wearer in outfit::Class::ALL {
        let class = match wearer {
            outfit::Class::Titan => Class::Titan,
            outfit::Class::Hunter => Class::Hunter,
            outfit::Class::Warlock => Class::Warlock,
        };
        for (place, slot) in outfit::Slot::ALL.into_iter().zip(Slot::ALL) {
            entries.push(entry(
                wearer.default_armor(place),
                &default_piece_name(wearer, place),
                Kind::Armor,
                Some(class),
                Some(slot),
                false,
            ));
        }
    }
    imports::Model::import(db, Game::Destiny2, "fixture-default-outfit", entries)
        .await
        .expect("default outfit imports");
}

/// Adds a reissue of the titan gauntlets (`REISSUED_ARMS`, season 1, so it
/// is the look's representative) to the catalog, and gives the shared
/// helmet ornament and the titan helmet a collectible each.
pub async fn seed_reissue_and_collectibles(
    db: &DatabaseConnection,
    shared_ornament: u32,
    titan_helmet: u32,
) {
    use catalog::items;
    use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter};

    let mut reissue = entry(
        REISSUED_ARMS,
        "Plate Gauntlets",
        Kind::Armor,
        Some(Class::Titan),
        Some(Slot::Arms),
        false,
    );
    reissue.season = Some(1);
    items::ActiveModel::from(reissue)
        .insert(db)
        .await
        .expect("reissue inserts");
    for (hash, collectible) in [
        (SHARED_HELMET_ORNAMENT, shared_ornament),
        (TITAN_HELMET, titan_helmet),
    ] {
        items::Entity::update_many()
            .col_expr(
                items::Column::CollectibleHash,
                sea_orm::sea_query::Expr::value(i64::from(collectible)),
            )
            .filter(items::Column::Hash.eq(i64::from(hash)))
            .exec(db)
            .await
            .expect("collectible set");
    }
}

/// A table of the animated dyes that animates these dyes (investment
/// hashes), for a test to put in the app's shared store before its first
/// request (see `server::animated_dyes::of`).
pub fn animating(hashes: &[u32]) -> cdn::AnimatedDyes {
    let mut bytes = b"D2DA".to_vec();
    let count = u32::try_from(hashes.len()).expect("few dyes");
    for word in [1_u32, count] {
        bytes.extend(word.to_le_bytes());
    }
    for hash in hashes {
        bytes.extend(hash.to_le_bytes());
        // Push constant 0, pop it into the primary emissive color.
        bytes.extend([4, 0, 1, 0, 0x42, 0x00, 0x52, 0x04]);
        bytes.extend([0_u8; 16]);
    }
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("dye-animations.bin");
    std::fs::write(&path, bytes).expect("table written");
    cdn::AnimatedDyes::read(&path)
}

/// A WebP file's header, what the server checks read: the RIFF header,
/// then a lossless (`VP8L`) chunk holding only the size. `padding` bytes
/// of metadata come after, to make the file larger. It is not a picture a
/// viewer could show, which the server never asks for.
pub fn webp(width: u32, height: u32, padding: usize) -> Vec<u8> {
    fn chunk(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut chunk = tag.to_vec();
        chunk.extend(u32::try_from(data.len()).expect("small").to_le_bytes());
        chunk.extend(data);
        if data.len() % 2 == 1 {
            chunk.push(0);
        }
        chunk
    }
    // Signature, then width - 1 and height - 1 on 14 bits each.
    let mut lossless = vec![0x2F];
    lossless.extend(((width - 1) | ((height - 1) << 14)).to_le_bytes());
    let mut chunks = chunk(b"VP8L", &lossless);
    if padding > 0 {
        chunks.extend(chunk(b"XMP ", &vec![b'x'; padding]));
    }
    let mut bytes = b"RIFF".to_vec();
    bytes.extend(
        u32::try_from(chunks.len() + 4)
            .expect("small")
            .to_le_bytes(),
    );
    bytes.extend(b"WEBP");
    bytes.extend(chunks);
    bytes
}
