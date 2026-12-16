//! A DIM (Destiny Item Manager) loadout, in this site's format.
//!
//! A DIM link is a share link (`dim.gg/<id>`) or DIM's import page with the loadout itself as JSON in its `loadout` query value. A
//! loadout lists its items by hash; its fashion is in `parameters.modsByBucket`, the plugs to put on the armor of each bucket, and an
//! item may carry its own plugs in `socketOverrides`. Both are mapped with the rules of [`CharacterOutfit`].

use std::collections::{BTreeSet, HashMap};

use dfl_types::guardian::{Body, Class};
use loco_rs::prelude::*;
use serde::Deserialize;

use super::character_outfit::{Assembly, CharacterOutfit, KINETIC_BUCKET, known_plugs};
use crate::Error;
use catalog::items::ModelExt as _;
use catalog::items::{self, Kind, Slot};
use catalog::manifest::definitions::ModelExt as _;
use catalog::manifest::definitions::{self, Kind as Definition};

/// Where a pasted DIM link leads.
#[derive(Debug, Clone, PartialEq)]
pub enum Link {
    /// A `dim.gg` share: its page holds the loadout.
    Share(String),
    /// The loadout itself.
    Loadout(DimLoadout),
}

/// Why a pasted text is not a DIM loadout link, in the words the visitor reads.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    #[error("This is not a DIM loadout link: paste a dim.gg link, or the link DIM's Share gives.")]
    NotALink,
    #[error("This DIM link does not hold a readable loadout.")]
    Unreadable,
    #[error("This DIM loadout is for any class: pick one class in DIM and share it again.")]
    AnyClass,
}

/// The part of a DIM loadout an outfit is made from.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DimLoadout {
    #[serde(default)]
    pub name: String,
    /// Bungie's `classType`: 0 to 2, or 3 for any class.
    pub class_type: i32,
    #[serde(default)]
    pub equipped: Vec<DimItem>,
    #[serde(default)]
    pub parameters: Parameters,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Parameters {
    /// Plugs to put on the equipped item of a bucket, by bucket hash.
    #[serde(default)]
    pub mods_by_bucket: HashMap<u32, Vec<u32>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DimItem {
    pub hash: u32,
    /// Plugs by socket index.
    #[serde(default)]
    pub socket_overrides: HashMap<String, u32>,
}

/// Reads a pasted DIM link: a share (`dim.gg/<id>`, `https://dim.gg/<id>/<name>`, or the bare id) or an address whose path ends in
/// `/loadouts` with the loadout in its `loadout` query value, as DIM itself reads them.
///
/// # Errors
/// [`LinkError::NotALink`] for anything else, [`LinkError::Unreadable`] when the loadout's JSON is not one.
pub fn read_link(text: &str) -> Result<Link, LinkError> {
    let text = text.trim();
    if let Some(id) = share_id(text) {
        return Ok(Link::Share(id.to_owned()));
    }
    let url = url::Url::parse(text).map_err(|_| LinkError::NotALink)?;
    if !url.path().ends_with("/loadouts") {
        return Err(LinkError::NotALink);
    }
    let (_, json) = url
        .query_pairs()
        .find(|(key, _)| key == "loadout")
        .ok_or(LinkError::NotALink)?;
    serde_json::from_str(&json)
        .map(Link::Loadout)
        .map_err(|_| LinkError::Unreadable)
}

/// The id of a `dim.gg` share: seven or more lowercase letters and digits, as DIM's own pattern has it.
fn share_id(text: &str) -> Option<&str> {
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"))
        .unwrap_or(text);
    let rest = rest.strip_prefix("dim.gg/").unwrap_or(rest);
    let id = rest.split('/').next()?;
    (id.len() >= 7
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()))
    .then_some(id)
}

/// The loadout a `dim.gg` share page links to: its "Open Loadout in DIM" address.
///
/// # Errors
/// [`LinkError::Unreadable`] when the page links to none.
pub fn loadout_of_share_page(html: &str) -> Result<DimLoadout, LinkError> {
    const IMPORT: &str = "https://app.destinyitemmanager.com/loadouts?";
    let start = html.find(IMPORT).ok_or(LinkError::Unreadable)?;
    let end = html[start..]
        .find(['"', '\'', '<', ' '])
        .map_or(html.len(), |end| start + end);
    match read_link(&html[start..end].replace("&amp;", "&")) {
        Ok(Link::Loadout(loadout)) => Ok(loadout),
        _ => Err(LinkError::Unreadable),
    }
}

impl DimLoadout {
    /// The outfit the loadout makes, looked up in the catalog.
    ///
    /// # Errors
    /// Database errors; [`LinkError::AnyClass`] (as [`Error::DimLink`]) for a loadout of any class.
    pub async fn outfit(&self, db: &DatabaseConnection) -> Result<CharacterOutfit, Error> {
        let class = Class::from_class_type(self.class_type).ok_or(LinkError::AnyClass)?;
        let catalog = items::Model::find_by_hashes(db, &self.hashes()).await?;
        let weapons: Vec<u32> = catalog
            .iter()
            .filter(|(_, item)| item.kind == Kind::Weapon.as_str())
            .map(|(hash, _)| *hash)
            .collect();
        let weapon_buckets = definitions::Model::values(db, Definition::WeaponBucket, &weapons)
            .await?
            .into_iter()
            .filter_map(|(hash, bucket)| Some((hash, bucket.parse().ok()?)))
            .collect();
        Ok(self.map(class, &catalog, &weapon_buckets))
    }

    /// The pure part of [`Self::outfit`].
    ///
    /// Each item goes by what the catalog says it is: armor to its slot, with the plugs of its bucket and its own; the kinetic weapon
    /// to the weapon. Everything else (subclass, other weapons, mods the catalog does not hold) is left out without a word. DIM does
    /// not know the body: the outfit is male, which the editor switches.
    #[must_use]
    pub fn map(
        &self,
        class: Class,
        catalog: &HashMap<u32, items::Model>,
        weapon_buckets: &HashMap<u32, u32>,
    ) -> CharacterOutfit {
        let mut assembly = Assembly::default();
        let mut worn = BTreeSet::new();
        for item in &self.equipped {
            let Some(known) = catalog.get(&item.hash) else {
                continue;
            };
            if known.kind == Kind::Armor.as_str() {
                let Some(slot) = known.slot.as_deref().and_then(Slot::from_name) else {
                    continue;
                };
                assembly.armor(
                    class,
                    slot,
                    Some(known),
                    &known_plugs(self.plugs(item, slot.bucket()), catalog),
                );
                worn.insert(slot);
            } else if known.kind == Kind::Weapon.as_str()
                && weapon_buckets.get(&item.hash) == Some(&KINETIC_BUCKET)
            {
                assembly.kinetic(
                    Some(known),
                    &known_plugs(self.plugs(item, KINETIC_BUCKET), catalog),
                );
            }
        }
        for slot in Slot::ALL {
            if !worn.contains(&slot) && self.parameters.mods_by_bucket.contains_key(&slot.bucket())
            {
                assembly.skip(format!(
                    "{}: the loadout has fashion for it but no armor piece",
                    slot.label()
                ));
            }
        }
        assembly.finish(class, Body::Male)
    }

    /// The plugs `item` gets: those of its bucket, then its own.
    fn plugs<'a>(&'a self, item: &'a DimItem, bucket: u32) -> impl Iterator<Item = u32> + 'a {
        let by_bucket = self
            .parameters
            .mods_by_bucket
            .get(&bucket)
            .into_iter()
            .flatten()
            .copied();
        by_bucket.chain(item.socket_overrides.values().copied())
    }

    /// Every hash the mapping may look up.
    fn hashes(&self) -> Vec<u32> {
        let mut hashes: Vec<u32> = self
            .equipped
            .iter()
            .flat_map(|item| {
                std::iter::once(item.hash).chain(item.socket_overrides.values().copied())
            })
            .chain(self.parameters.mods_by_bucket.values().flatten().copied())
            .collect();
        hashes.sort_unstable();
        hashes.dedup();
        hashes
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const HELMET_BUCKET: u32 = 3_448_274_439;
    const CHEST_BUCKET: u32 = 14_239_492;

    fn entry(hash: i64, kind: Kind, class: Option<Class>, slot: Option<Slot>) -> items::Model {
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
            exotic: false,
            asset: json!({}),
            dye_slots: json!({}),
            look_key: String::new(),
            collectible_hash: None,
            source: None,
            colors: None,
            palette: None,
        }
    }

    fn loadout(value: serde_json::Value) -> DimLoadout {
        serde_json::from_value(value).expect("a DIM loadout")
    }

    #[test]
    fn reads_every_link_dim_reads() {
        for share in [
            "dim.gg/vwr4doi",
            "https://dim.gg/vwr4doi/Equipped",
            "vwr4doi",
        ] {
            assert_eq!(
                read_link(share),
                Ok(Link::Share("vwr4doi".to_owned())),
                "{share}"
            );
        }
        let url = "https://beta.destinyitemmanager.com/4611686018/d2/loadouts?loadout=%7B%22name%22%3A%22A%20B%22%2C%22classType%22%3A2%7D";
        let Ok(Link::Loadout(read)) = read_link(url) else {
            panic!("a loadout")
        };
        assert_eq!((read.name.as_str(), read.class_type), ("A B", 2));
        assert_eq!(
            read_link("https://example.com/loadouts?other=1"),
            Err(LinkError::NotALink)
        );
        assert_eq!(read_link("hello"), Err(LinkError::NotALink));
        assert_eq!(
            read_link("https://app.destinyitemmanager.com/loadouts?loadout=%7Bnot"),
            Err(LinkError::Unreadable)
        );
    }

    #[test]
    fn finds_the_loadout_a_share_page_links_to() {
        let page = r#"<p><a href="https://app.destinyitemmanager.com/loadouts?loadout=%7B%22classType%22%3A0%7D&amp;x=1">Open Loadout in DIM</a></p>"#;
        assert_eq!(
            loadout_of_share_page(page).map(|read| read.class_type),
            Ok(0)
        );
        assert_eq!(
            loadout_of_share_page("<p>nothing</p>"),
            Err(LinkError::Unreadable)
        );
    }

    #[test]
    fn maps_armor_with_the_fashion_of_its_bucket_and_the_kinetic_weapon() {
        let catalog = HashMap::from([
            (
                10,
                entry(10, Kind::Armor, Some(Class::Warlock), Some(Slot::Helmet)),
            ),
            (
                11,
                entry(11, Kind::Ornament, Some(Class::Warlock), Some(Slot::Helmet)),
            ),
            (12, entry(12, Kind::Shader, None, None)),
            (40, entry(40, Kind::Weapon, None, None)),
            (41, entry(41, Kind::Weapon, None, None)),
        ]);
        let weapon_buckets = HashMap::from([(40, 2_465_295_065), (41, KINETIC_BUCKET)]);
        let read = loadout(json!({
            "classType": 2,
            "equipped": [{ "hash": 40 }, { "hash": 41, "socketOverrides": { "0": 12 } }, { "hash": 10 }, { "hash": 99 }],
            "parameters": { "modsByBucket": { HELMET_BUCKET.to_string(): [12, 11], CHEST_BUCKET.to_string(): [12] } }
        }));
        let outfit = read.map(Class::Warlock, &catalog, &weapon_buckets);
        let helmet = &outfit.payload.slots[&Slot::Helmet];
        assert_eq!(
            (helmet.item, helmet.ornament, helmet.shader),
            (10, Some(11), Some(12))
        );
        let weapon = outfit.payload.weapon.expect("the kinetic weapon");
        assert_eq!((weapon.item, weapon.shader), (41, Some(12)));
        assert_eq!(outfit.payload.slots.len(), 1);
        assert_eq!(
            outfit.skipped,
            ["Chest armor: the loadout has fashion for it but no armor piece"]
        );
    }
}
