use std::collections::HashMap;

use bungie::{ItemDefinition, Profile};
use catalog::items::{self, Kind, Slot};
use dfl_types::guardian::Class;
use serde_json::json;
use wardrobe::character_outfit::DEFAULT_SHADER;

use super::*;
use crate::test_support::{armor_definition, entries};

const ARMS_BUCKET: u32 = 3_551_918_588;

fn entry(
    hash: i64,
    kind: Kind,
    class: Option<Class>,
    slot: Option<Slot>,
    exotic: bool,
) -> items::Model {
    items::Model {
        created_at: chrono::Utc::now().into(),
        updated_at: chrono::Utc::now().into(),
        id: hash,
        hash,
        kind: kind.as_str().to_owned(),
        class: class.map(|c| c.as_str().to_owned()),
        slot: slot.map(|s| s.as_str().to_owned()),
        name: format!("Item {hash}"),
        icon: None,
        season: None,
        exotic,
        asset: json!({}),
        dye_slots: json!({}),
        look_key: String::new(),
        collectible_hash: None,
        source: None,
        colors: None,
        palette: None,
        game: "destiny2".to_owned(),
    }
}

fn catalog() -> HashMap<u32, items::Model> {
    let titan = Some(Class::Titan);
    let arms = Some(Slot::Arms);
    [
        entry(2001, Kind::Ornament, titan, arms, false),
        entry(2002, Kind::Ornament, Some(Class::Hunter), arms, false),
        entry(2003, Kind::Ornament, titan, Some(Slot::Helmet), false),
        entry(2004, Kind::Ornament, titan, arms, true),
        entry(2005, Kind::Ornament, None, arms, false),
        entry(3001, Kind::Shader, None, None, false),
        entry(3002, Kind::Shader, None, None, false),
        entry(4001, Kind::Weapon, None, None, false),
    ]
    .into_iter()
    .map(|item| (u32::try_from(item.hash).expect("small hash"), item))
    .collect()
}

/// A Titan wearing gauntlets `i1` whose shader (socket 4) and ornament
/// (socket 10) hold `shader` and `ornament`.
fn wearing(shader: u32, ornament: u32, plug_sets: &serde_json::Value) -> Profile {
    let mut sockets: Vec<serde_json::Value> = (0..12)
        .map(|_| json!({ "plugHash": 1, "isEnabled": true }))
        .collect();
    sockets[4] = json!({ "plugHash": shader, "isEnabled": true });
    sockets[10] = json!({ "plugHash": ornament, "isEnabled": true });
    let mut profile = json!({
        "characters": { "data": { "c1": {
            "characterId": "c1", "classType": 0,
        } } },
        "characterEquipment": { "data": { "c1": { "items": [
            { "itemHash": 77, "bucketHash": ARMS_BUCKET, "itemInstanceId": "i1" },
        ] } } },
        "itemComponents": { "sockets": { "data": { "i1": { "sockets": sockets } } } },
    });
    profile
        .as_object_mut()
        .expect("an object")
        .extend(plug_sets.as_object().cloned().expect("an object"));
    serde_json::from_value(profile).expect("valid profile")
}

/// What `plan` would decide for the gauntlets, without asking Bungie.
fn plan_arms(
    profile: &Profile,
    definition: &ItemDefinition,
    ornament: Option<u32>,
    shader: Option<u32>,
) -> (Plan, Plan) {
    plan_arms_in(&catalog(), profile, definition, None, ornament, shader)
}

/// The equipped gauntlets are item 77; `piece` is the outfit's.
fn plan_arms_in(
    catalog: &HashMap<u32, items::Model>,
    profile: &Profile,
    definition: &ItemDefinition,
    piece: Option<u32>,
    ornament: Option<u32>,
    shader: Option<u32>,
) -> (Plan, Plan) {
    let character = profile.character("c1").expect("a character");
    let wearer = Wearer {
        profile,
        character,
        catalog,
    };
    let equipped = Equipped {
        item_hash: 77,
        instance: "i1",
        definition,
        sockets: profile.sockets("i1"),
    };
    let found = CosmeticSockets::find(entries(definition));
    (
        wearer.plan_ornament(Slot::Arms, piece, ornament, &equipped, &found),
        wearer.plan_shader(shader, &equipped, &found),
    )
}

fn insert(socket: usize, plug: u32) -> Plan {
    Plan::Insert(Insert {
        instance: "i1".to_owned(),
        socket,
        plug,
    })
}

fn skipped(plan: &Plan) -> &str {
    match plan {
        Plan::Settled(Outcome::Skipped(why)) => why,
        other => panic!("expected a skip, got {other:?}"),
    }
}

#[test]
fn inserts_the_outfits_ornament_and_shader() {
    let profile = wearing(DEFAULT_SHADER, 702_981_643, &json!({}));
    let plans = plan_arms(&profile, &armor_definition(5), Some(2001), Some(3001));
    assert_eq!(plans, (insert(10, 2001), insert(4, 3001)));
}

#[test]
fn leaves_what_is_in_place() {
    let profile = wearing(3001, 2001, &json!({}));
    let plans = plan_arms(&profile, &armor_definition(5), Some(2001), Some(3001));
    assert_eq!(
        plans,
        (
            Plan::Settled(Outcome::AlreadyInPlace),
            Plan::Settled(Outcome::AlreadyInPlace)
        )
    );
}

#[test]
fn no_ornament_and_no_shader_restore_the_defaults() {
    let worn = wearing(3001, 2001, &json!({}));
    let plans = plan_arms(&worn, &armor_definition(5), None, None);
    assert_eq!(plans, (insert(10, 702_981_643), insert(4, DEFAULT_SHADER)));

    // Already default: either default ornament counts.
    let bare = wearing(DEFAULT_SHADER, 3_854_296_178, &json!({}));
    let plans = plan_arms(&bare, &armor_definition(5), None, None);
    assert_eq!(
        plans,
        (
            Plan::Settled(Outcome::AlreadyInPlace),
            Plan::Settled(Outcome::AlreadyInPlace)
        )
    );
}

#[test]
fn an_ornament_must_fit_the_equipped_piece() {
    let profile = wearing(DEFAULT_SHADER, 702_981_643, &json!({}));
    let plan =
        |ornament, tier| plan_arms(&profile, &armor_definition(tier), Some(ornament), None).0;
    assert!(
        skipped(&plan(2002, 5)).contains("does not fit"),
        "another class"
    );
    assert!(
        skipped(&plan(2003, 5)).contains("does not fit"),
        "another slot"
    );
    assert!(skipped(&plan(2004, 5)).contains("only fits exotic armor"));
    assert_eq!(plan(2004, 6), insert(10, 2004));
    assert_eq!(
        plan(2005, 5),
        insert(10, 2005),
        "shared ornaments fit every class"
    );
    assert!(skipped(&plan(9999, 5)).contains("not in the catalog"));
    assert!(
        skipped(&plan(3001, 5)).contains("not in the catalog"),
        "a shader is no ornament"
    );
}

#[test]
fn a_legendary_armor_piece_is_a_transmog_ornament() {
    let titan = Some(Class::Titan);
    let arms = Some(Slot::Arms);
    let mut catalog = catalog();
    for entry in [
        entry(77, Kind::Armor, titan, arms, false),
        entry(6001, Kind::Armor, titan, arms, false),
        entry(6002, Kind::Armor, titan, arms, true),
        entry(6003, Kind::Armor, titan, Some(Slot::Helmet), false),
        entry(6004, Kind::Armor, Some(Class::Hunter), arms, false),
    ] {
        catalog.insert(u32::try_from(entry.hash).expect("small hash"), entry);
    }
    let profile = wearing(DEFAULT_SHADER, 702_981_643, &json!({}));
    let plan = |ornament, tier| {
        plan_arms_in(
            &catalog,
            &profile,
            &armor_definition(tier),
            None,
            Some(ornament),
            None,
        )
        .0
    };
    assert_eq!(plan(6001, 5), insert(10, 6001), "same class and slot");
    assert!(skipped(&plan(6002, 5)).contains("exotic armor takes no other armor's look"));
    assert!(
        skipped(&plan(6003, 5)).contains("armor for this slot"),
        "another slot"
    );
    assert!(
        skipped(&plan(6004, 5)).contains("armor for this slot"),
        "another class"
    );
    assert!(skipped(&plan(77, 5)).contains("the piece itself"));
    // An armor piece is only judged against a piece we know.
    catalog.remove(&77);
    let plan = plan_arms_in(
        &catalog,
        &profile,
        &armor_definition(5),
        None,
        Some(6001),
        None,
    )
    .0;
    assert!(skipped(&plan).contains("equipped piece is not in the catalog"));
}

#[test]
fn without_an_ornament_the_outfits_piece_is_the_look() {
    let titan = Some(Class::Titan);
    let arms = Some(Slot::Arms);
    let mut catalog = catalog();
    let mut twin = entry(6005, Kind::Armor, titan, arms, false);
    twin.look_key = "same".to_owned();
    let mut worn = entry(77, Kind::Armor, titan, arms, false);
    worn.look_key = "same".to_owned();
    for entry in [
        worn,
        twin,
        entry(6001, Kind::Armor, titan, arms, false),
        entry(6002, Kind::Armor, titan, arms, true),
    ] {
        catalog.insert(u32::try_from(entry.hash).expect("small hash"), entry);
    }
    // The gauntlets wear a default ornament.
    let profile = wearing(DEFAULT_SHADER, 702_981_643, &json!({}));
    let plan = |piece| {
        plan_arms_in(
            &catalog,
            &profile,
            &armor_definition(5),
            Some(piece),
            None,
            None,
        )
        .0
    };
    assert_eq!(
        plan(6001,),
        insert(10, 6001),
        "another legendary: its transmog"
    );
    assert!(skipped(&plan(6002)).contains("Item 6002 is exotic: equip it in game"));
    assert_eq!(
        plan(77),
        Plan::Settled(Outcome::AlreadyInPlace),
        "the piece worn"
    );
    assert_eq!(
        plan(6005),
        Plan::Settled(Outcome::AlreadyInPlace),
        "a piece of the same look"
    );
}

#[test]
fn an_unknown_shader_is_refused() {
    let profile = wearing(DEFAULT_SHADER, 702_981_643, &json!({}));
    let (_, shader) = plan_arms(&profile, &armor_definition(5), None, Some(2001));
    assert!(skipped(&shader).contains("not in the catalog"));
}

#[test]
fn pieces_without_the_sockets_are_skipped() {
    let profile = wearing(3001, 2001, &json!({}));
    let bare: ItemDefinition =
        serde_json::from_value(json!({ "sockets": { "socketEntries": [] } }))
            .expect("valid definition");
    let (ornament, shader) = plan_arms(&profile, &bare, Some(2001), Some(3001));
    assert!(skipped(&ornament).contains("no ornament socket"));
    assert!(skipped(&shader).contains("no shader socket"));
}

#[test]
fn a_shader_the_player_lacks_is_not_replaced() {
    // Shader 3001 is worn; the plug set of the socket lists it as locked.
    let locked = json!({ "profilePlugSets": { "data": { "plugs": {
        "236342179": [
            { "plugItemHash": 3001, "enabled": false },
            { "plugItemHash": 3002, "enabled": true },
        ],
    } } } });
    let profile = wearing(3001, 702_981_643, &locked);
    let (_, shader) = plan_arms(&profile, &armor_definition(5), None, Some(3002));
    assert!(skipped(&shader).contains("would lose it"));

    // Unlocked, or not listed anywhere we can read: replaced.
    let unlocked = json!({ "profilePlugSets": { "data": { "plugs": {
        "236342179": [{ "plugItemHash": 3001, "enabled": true }],
    } } } });
    let profile = wearing(3001, 702_981_643, &unlocked);
    let (_, shader) = plan_arms(&profile, &armor_definition(5), None, Some(3002));
    assert_eq!(shader, insert(4, 3002));
    let unknown = wearing(3001, 702_981_643, &json!({}));
    let (_, shader) = plan_arms(&unknown, &armor_definition(5), None, Some(3002));
    assert_eq!(shader, insert(4, 3002));

    // The default shader is always free to replace.
    let default = wearing(DEFAULT_SHADER, 702_981_643, &locked);
    let (_, shader) = plan_arms(&default, &armor_definition(5), None, Some(3002));
    assert_eq!(shader, insert(4, 3002));
}
