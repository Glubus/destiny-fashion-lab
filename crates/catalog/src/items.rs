use std::collections::{BTreeMap, BTreeSet, HashMap};

use dfl_types::guardian::Class;

use crate::Error;
use loco_rs::{
    controller::views::pagination::PagerMeta,
    model::query::{PageResponse, PaginationQuery},
};
use sea_orm::{
    ActiveValue, ColumnTrait, Condition, ConnectionTrait, DatabaseConnection, DerivePartialModel,
    EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect,
    sea_query::{Expr, LikeExpr},
};
use serde::{Deserialize, Serialize};

pub use entities::items::{ActiveModel, Column, Entity, Model};
pub type Items = Entity;

/// What a catalog entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Armor,
    Ornament,
    Shader,
    Weapon,
}

impl Kind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Armor => "armor",
            Self::Ornament => "ornament",
            Self::Shader => "shader",
            Self::Weapon => "weapon",
        }
    }
}

/// An armor slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Helmet,
    Arms,
    Chest,
    Legs,
    ClassItem,
}

impl Slot {
    /// Every slot, in the order an outfit lists them.
    pub const ALL: [Self; 5] = [
        Self::Helmet,
        Self::Arms,
        Self::Chest,
        Self::Legs,
        Self::ClassItem,
    ];

    /// Readable name, for messages.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Helmet => "Helmet",
            Self::Arms => "Gauntlets",
            Self::Chest => "Chest armor",
            Self::Legs => "Leg armor",
            Self::ClassItem => "Class item",
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Helmet => "helmet",
            Self::Arms => "arms",
            Self::Chest => "chest",
            Self::Legs => "legs",
            Self::ClassItem => "class_item",
        }
    }

    /// The slot [`Self::as_str`] names, as the catalog stores it.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|slot| slot.as_str() == name)
    }

    /// Slot of an armor piece, from `inventory.bucketTypeHash`.
    #[must_use]
    pub const fn from_bucket(bucket: u32) -> Option<Self> {
        match bucket {
            3_448_274_439 => Some(Self::Helmet),
            3_551_918_588 => Some(Self::Arms),
            14_239_492 => Some(Self::Chest),
            20_886_954 => Some(Self::Legs),
            1_585_787_867 => Some(Self::ClassItem),
            _ => None,
        }
    }

    /// Slot of an ornament, from the last token of its plug category.
    fn from_token(token: &str) -> Option<Self> {
        match token {
            "head" => Some(Self::Helmet),
            "arms" => Some(Self::Arms),
            "chest" => Some(Self::Chest),
            "legs" => Some(Self::Legs),
            "class" => Some(Self::ClassItem),
            _ => None,
        }
    }
}

/// `itemType` of armor pieces.
const ITEM_TYPE_ARMOR: i32 = 2;
/// `itemType` of weapons.
const ITEM_TYPE_WEAPON: i32 = 3;
/// `inventory.tierType` of exotic items.
const TIER_EXOTIC: i32 = 6;
/// Plug category of every shader.
const SHADER_PLUG: &str = "shader";
/// `DestinyArtDyeChannelDefinition` hashes of the armor dye channels, in
/// channel order: plate, cloth, suit.
const ARMOR_DYE_CHANNELS: [u32; 3] = [662_199_250, 1_367_384_683, 218_592_586];
/// Hashes of the weapon dye channels, in channel order: Weapon1, Weapon2,
/// Weapon3.
const WEAPON_DYE_CHANNELS: [u32; 3] = [1_667_433_279, 1_667_433_278, 1_667_433_277];

/// The fields of a `DestinyInventoryItemDefinition` that the catalog uses.
/// Everything else in the ~200 MB file is skipped by serde.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Definition {
    pub hash: u32,
    #[serde(default)]
    pub display_properties: DisplayProperties,
    #[serde(default)]
    pub item_type: i32,
    #[serde(default)]
    pub class_type: i32,
    #[serde(default)]
    pub inventory: Inventory,
    pub plug: Option<Plug>,
    #[serde(default)]
    pub redacted: bool,
    pub season_hash: Option<u32>,
    pub translation_block: Option<TranslationBlock>,
    /// The collectible (`DestinyCollectibleDefinition`) that records whether
    /// the account unlocked this item.
    pub collectible_hash: Option<u32>,
    /// What the game calls this kind of item ("Package", "Bright Engram"),
    /// in the language of the definitions read.
    #[serde(default)]
    pub item_type_display_name: String,
    /// What a package or an engram holds.
    pub preview: Option<Preview>,
}

/// The `preview` of a definition: the items a package or an engram holds.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    #[serde(default)]
    pub derived_item_categories: Vec<DerivedCategory>,
}

#[derive(Debug, Default, Deserialize)]
pub struct DerivedCategory {
    #[serde(default)]
    pub items: Vec<DerivedItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DerivedItem {
    pub item_hash: u32,
}

impl Preview {
    /// The hashes of the items held.
    pub fn held(&self) -> impl Iterator<Item = u32> + '_ {
        self.derived_item_categories
            .iter()
            .flat_map(|category| &category.items)
            .map(|item| item.item_hash)
    }
}

/// Which dye channel each dye of the item's gear file applies to.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationBlock {
    #[serde(default)]
    pub default_dyes: Vec<DyeReference>,
    #[serde(default)]
    pub custom_dyes: Vec<DyeReference>,
    #[serde(default)]
    pub locked_dyes: Vec<DyeReference>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DyeReference {
    /// The `investment_hash` of a dye in the gear file.
    pub dye_hash: u32,
    pub channel_hash: u32,
}

#[derive(Debug, Default, Deserialize)]
pub struct DisplayProperties {
    #[serde(default)]
    pub name: String,
    pub icon: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    #[serde(default)]
    pub bucket_type_hash: u32,
    #[serde(default)]
    pub tier_type: i32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plug {
    #[serde(default)]
    pub plug_category_identifier: String,
}

/// Where a definition lands in the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub kind: Kind,
    pub class: Option<Class>,
    pub slot: Option<Slot>,
    pub exotic: bool,
}

impl Definition {
    /// Classifies the definition, or `None` when it is not a catalog object
    /// or cannot be shown (redacted, unnamed).
    ///
    /// Armor is tested first: current armor pieces are also plugs of the
    /// `armor_skins_*` categories (they double as transmog ornaments).
    #[must_use]
    pub fn placement(&self) -> Option<Placement> {
        if self.redacted || self.display_properties.name.is_empty() {
            return None;
        }
        if self.item_type == ITEM_TYPE_ARMOR {
            return Some(Placement {
                kind: Kind::Armor,
                class: Some(Class::from_class_type(self.class_type)?),
                slot: Some(Slot::from_bucket(self.inventory.bucket_type_hash)?),
                exotic: self.inventory.tier_type == TIER_EXOTIC,
            });
        }
        if self.item_type == ITEM_TYPE_WEAPON {
            return Some(Placement {
                kind: Kind::Weapon,
                class: None,
                slot: None,
                exotic: self.inventory.tier_type == TIER_EXOTIC,
            });
        }
        let category = self.plug.as_ref()?.plug_category_identifier.as_str();
        if category == SHADER_PLUG {
            return Some(Placement {
                kind: Kind::Shader,
                class: None,
                slot: None,
                exotic: false,
            });
        }
        ornament_placement(category)
    }

    /// Builds the catalog row, or `None` when the gear asset has no 3D data
    /// for this kind of object.
    #[must_use]
    pub fn into_entry(self, placement: Placement, asset: serde_json::Value) -> Option<Entry> {
        if !has_render_data(placement.kind, &asset) {
            return None;
        }
        let dye_slots = self.dye_slots(placement.kind);
        Some(Entry {
            hash: self.hash,
            placement,
            name: self.display_properties.name,
            icon: self.display_properties.icon,
            season: self.season_hash,
            collectible_hash: self.collectible_hash,
            source: None,
            asset,
            dye_slots,
        })
    }

    /// Dye investment hash → channel index, for the dyes of the translation
    /// block that color this kind of object: weapon channels for weapons,
    /// armor channels for everything else. Shaders carry dyes for both with
    /// distinct hashes; keeping them apart stops armor from picking a weapon
    /// dye, as both map onto indices 0..2.
    fn dye_slots(&self, kind: Kind) -> BTreeMap<u32, u8> {
        let Some(block) = &self.translation_block else {
            return BTreeMap::new();
        };
        let channels = match kind {
            Kind::Weapon => &WEAPON_DYE_CHANNELS,
            Kind::Armor | Kind::Ornament | Kind::Shader => &ARMOR_DYE_CHANNELS,
        };
        [&block.default_dyes, &block.custom_dyes, &block.locked_dyes]
            .into_iter()
            .flatten()
            .filter_map(|dye| {
                let channel = channels.iter().position(|&c| c == dye.channel_hash)?;
                Some((dye.dye_hash, u8::try_from(channel).expect("3 channels")))
            })
            .collect()
    }
}

/// Parses `armor_skins_<class|shared>[_exotic]_<slot>`. Faction-era
/// categories (`v300_armor_skins_*`, ...) and `armor_skins_empty` don't match.
fn ornament_placement(category: &str) -> Option<Placement> {
    let rest = category.strip_prefix("armor_skins_")?;
    let (owner, rest) = rest.split_once('_')?;
    let (exotic, slot) = match rest.strip_prefix("exotic_") {
        Some(slot) => (true, slot),
        None => (false, rest),
    };
    let class = match owner {
        "shared" => None,
        token => Some(Class::from_token(token)?),
    };
    Some(Placement {
        kind: Kind::Ornament,
        class,
        slot: Some(Slot::from_token(slot)?),
        exotic,
    })
}

/// CDN paths of the gear files, meshes and texture containers of a gear
/// asset (`{gear: [..], content: [{geometry: [..], textures: [..]}]}`).
fn asset_files(asset: &serde_json::Value) -> impl Iterator<Item = String> + '_ {
    use dfl_types::cdn::{GEAR, GEOMETRY, TEXTURES};

    fn names(value: Option<&serde_json::Value>) -> impl Iterator<Item = &str> {
        value
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
    }
    let gear = names(asset.get("gear")).map(|name| format!("{GEAR}{name}"));
    let content = asset
        .get("content")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten();
    let parts = content.flat_map(|content| {
        let meshes = names(content.get("geometry")).map(|name| format!("{GEOMETRY}{name}"));
        let textures = names(content.get("textures")).map(|name| format!("{TEXTURES}{name}"));
        meshes.chain(textures)
    });
    gear.chain(parts)
}

/// Armor, ornaments and weapons need geometry; shaders only need their gear file
/// (dyes), they have no mesh of their own.
fn has_render_data(kind: Kind, asset: &serde_json::Value) -> bool {
    let non_empty = |value: &serde_json::Value| value.as_array().is_some_and(|a| !a.is_empty());
    match kind {
        Kind::Shader => asset.get("gear").is_some_and(non_empty),
        Kind::Armor | Kind::Ornament | Kind::Weapon => asset
            .get("content")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|content| {
                content
                    .iter()
                    .any(|c| c.get("geometry").is_some_and(non_empty))
            }),
    }
}

/// Identifies what an item looks like: reissues and transmog copies of one
/// model share it. It is a digest of the kind, class, slot, name and the
/// sorted geometry files (the gear files for shaders, which have no mesh).
#[must_use]
pub fn look_key(placement: Placement, name: &str, asset: &serde_json::Value) -> String {
    use sha2::{Digest, Sha256};

    let mut files = BTreeSet::new();
    let names = |value: Option<&serde_json::Value>| {
        value
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    if placement.kind == Kind::Shader {
        files.extend(names(asset.get("gear")));
    } else {
        for content in asset
            .get("content")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
        {
            files.extend(names(content.get("geometry")));
        }
    }
    let mut digest = Sha256::new();
    for part in [
        placement.kind.as_str(),
        placement.class.map_or("", Class::as_str),
        placement.slot.map_or("", Slot::as_str),
        name,
    ] {
        digest.update(part.as_bytes());
        digest.update([0]);
    }
    for file in &files {
        digest.update(file.as_bytes());
        digest.update([0]);
    }
    hex::encode(&digest.finalize()[..16])
}

/// A catalog row ready to be inserted.
#[derive(Debug, Clone)]
pub struct Entry {
    pub hash: u32,
    pub placement: Placement,
    pub name: String,
    pub icon: Option<String>,
    pub season: Option<u32>,
    pub collectible_hash: Option<u32>,
    /// Where the item comes from, see [`clean_source`].
    pub source: Option<String>,
    pub asset: serde_json::Value,
    /// Dye investment hash → dye channel: 0 plate, 1 cloth, 2 suit for armor,
    /// ornaments and shaders; 0..2 = Weapon1..3 for weapons.
    pub dye_slots: BTreeMap<u32, u8>,
}

impl From<Entry> for ActiveModel {
    fn from(entry: Entry) -> Self {
        let Placement {
            kind,
            class,
            slot,
            exotic,
        } = entry.placement;
        let look_key = look_key(entry.placement, &entry.name, &entry.asset);
        Self {
            hash: ActiveValue::Set(i64::from(entry.hash)),
            kind: ActiveValue::Set(kind.as_str().to_owned()),
            class: ActiveValue::Set(class.map(|c| c.as_str().to_owned())),
            slot: ActiveValue::Set(slot.map(|s| s.as_str().to_owned())),
            name: ActiveValue::Set(entry.name),
            icon: ActiveValue::Set(entry.icon),
            season: ActiveValue::Set(entry.season.map(i64::from)),
            exotic: ActiveValue::Set(exotic),
            look_key: ActiveValue::Set(look_key),
            collectible_hash: ActiveValue::Set(entry.collectible_hash.map(i64::from)),
            source: ActiveValue::Set(entry.source),
            asset: ActiveValue::Set(entry.asset),
            dye_slots: ActiveValue::Set(serde_json::json!(entry.dye_slots)),
            ..Default::default()
        }
    }
}

/// Catalog list filters. `class` also matches class-agnostic objects
/// (shaders, shared ornaments), which fit every class.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::IntoParams))]
#[cfg_attr(feature = "openapi", into_params(parameter_in = Query))]
pub struct Filter {
    /// Only this kind of entry.
    pub kind: Option<Kind>,
    /// Only this class, plus what fits every class (shaders, shared ornaments).
    pub class: Option<Class>,
    /// Only this armor slot.
    pub slot: Option<Slot>,
    /// Part of the name.
    pub q: Option<String>,
    /// `true`: only what the signed-in account owns, looks included (needs
    /// the session cookie).
    pub owned: Option<bool>,
}

/// Longest name search, in characters: item names are shorter.
const SEARCH_MAX_CHARS: usize = 64;

/// The `LIKE` pattern of a name search: `q` (its first
/// [`SEARCH_MAX_CHARS`] characters) anywhere in the name, its `%` and `_`
/// taken literally.
fn name_pattern(q: &str) -> LikeExpr {
    let mut pattern = String::from("%");
    for c in q.chars().take(SEARCH_MAX_CHARS) {
        if matches!(c, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    LikeExpr::new(pattern).escape('\\')
}

/// A catalog row without its asset, for lists.
#[derive(Debug, Clone, DerivePartialModel)]
#[sea_orm(entity = "Entity")]
pub struct Summary {
    pub hash: i64,
    pub name: String,
    pub icon: Option<String>,
    pub kind: String,
    pub class: Option<String>,
    pub slot: Option<String>,
    pub exotic: bool,
    pub source: Option<String>,
    /// Dye investment hash → armor dye channel.
    pub dye_slots: serde_json::Value,
}

/// What a collectible's `sourceString` says about where the item comes from,
/// without the "Source: " prefix the game puts on it (the site writes its own
/// label). `None` when nothing is left.
#[must_use]
pub fn clean_source(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let text = raw.strip_prefix("Source:").unwrap_or(raw).trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Keeps one row per look: the newest (highest season, then highest hash).
/// Rows without a key (a catalog from before the keys) stand alone.
const NEWEST_OF_ITS_LOOK: &str = "(items.look_key = '' OR NOT EXISTS (\
    SELECT 1 FROM items newer WHERE newer.look_key = items.look_key AND (\
        COALESCE(newer.season, 0) > COALESCE(items.season, 0) OR (\
            COALESCE(newer.season, 0) = COALESCE(items.season, 0) AND newer.hash > items.hash))))";

/// Rows per insert statement: 13 bound columns each stays far below
/// `SQLite`'s 32 766 variables.
const INSERT_BATCH: usize = 1000;

/// What the items table can do beyond what sea-orm gives [`Model`]. A trait,
/// because the entity lives in the `entities` crate and an inherent `impl` of
/// it cannot.
#[allow(async_fn_in_trait)]
pub trait ModelExt: Sized {
    /// # Errors
    /// [`Error::NotFound`] when no item has this hash.
    async fn find_by_hash(db: &DatabaseConnection, hash: u32) -> Result<Self, Error>;

    /// Paths on Bungie's CDN of every file the catalog's items use (gear
    /// files, meshes, texture containers, icons), each once, sorted.
    ///
    /// # Errors
    /// Database errors.
    async fn cdn_files(db: &DatabaseConnection) -> Result<Vec<String>, Error>;

    /// The same as [`Self::find_by_hashes`] without the assets, for what
    /// only names and shows an item.
    ///
    /// # Errors
    /// Database errors.
    async fn find_summaries(
        db: &DatabaseConnection,
        hashes: &[u32],
    ) -> Result<HashMap<u32, Summary>, Error>;

    /// Why this entry cannot be the ornament of `piece` (an armor piece),
    /// `None` when it can. An ornament fits its slot and class (or is
    /// shared), and an exotic ornament needs an exotic piece. A legendary
    /// armor piece of the same class and slot fits a legendary piece too:
    /// the game's transmog, where the armor itself is the ornament plug.
    #[must_use]
    fn ornament_misfit(&self, piece: &Self) -> Option<String>;

    /// Items with these hashes, keyed by hash; unknown hashes are absent.
    ///
    /// # Errors
    /// Database errors.
    async fn find_by_hashes(
        db: &DatabaseConnection,
        hashes: &[u32],
    ) -> Result<HashMap<u32, Self>, Error>;

    /// One page of the catalog, sorted by name; `only` restricts it to
    /// these hashes.
    ///
    /// # Errors
    /// Database errors.
    async fn search(
        db: &DatabaseConnection,
        filter: &Filter,
        pagination: &PaginationQuery,
        only: Option<&[u32]>,
    ) -> Result<PageResponse<Summary>, Error>;

    /// Replaces the whole catalog with `entries`. Runs on the caller's
    /// transaction so the swap is atomic with the import record.
    ///
    /// # Errors
    /// Database errors.
    async fn replace_all<C>(db: &C, entries: Vec<Entry>) -> Result<(), Error>
    where
        C: ConnectionTrait;
}

impl ModelExt for Model {
    async fn find_by_hash(db: &DatabaseConnection, hash: u32) -> Result<Self, Error> {
        Entity::find()
            .filter(Column::Hash.eq(i64::from(hash)))
            .one(db)
            .await?
            .ok_or(Error::NotFound { hash })
    }

    async fn cdn_files(db: &DatabaseConnection) -> Result<Vec<String>, Error> {
        let rows: Vec<(serde_json::Value, Option<String>)> = Entity::find()
            .select_only()
            .column(Column::Asset)
            .column(Column::Icon)
            .into_tuple()
            .all(db)
            .await?;
        let mut files = BTreeSet::new();
        for (asset, icon) in &rows {
            files.extend(asset_files(asset));
            if let Some(icon) = icon {
                files.insert(icon.trim_start_matches('/').to_owned());
            }
        }
        Ok(files.into_iter().collect())
    }

    async fn find_summaries(
        db: &DatabaseConnection,
        hashes: &[u32],
    ) -> Result<HashMap<u32, Summary>, Error> {
        let items = Entity::find()
            .filter(Column::Hash.is_in(hashes.iter().copied().map(i64::from)))
            .into_partial_model::<Summary>()
            .all(db)
            .await?;
        Ok(items
            .into_iter()
            .filter_map(|item| Some((u32::try_from(item.hash).ok()?, item)))
            .collect())
    }

    fn ornament_misfit(&self, piece: &Self) -> Option<String> {
        let (class, slot) = (piece.class.as_deref(), piece.slot.as_deref());
        if self.kind == Kind::Ornament.as_str() {
            if self.slot.as_deref() != slot {
                return Some(format!("is not for {}", slot.unwrap_or("this slot")));
            }
            if self.class.is_some() && self.class.as_deref() != class {
                return Some(format!("is not for {}", class.unwrap_or("this class")));
            }
            if self.exotic && !piece.exotic {
                return Some(format!("is for exotics and {} is not exotic", piece.name));
            }
            return None;
        }
        if self.kind == Kind::Armor.as_str() {
            if self.class.as_deref() != class || self.slot.as_deref() != slot {
                return Some(format!(
                    "is not {} armor for this slot",
                    class.unwrap_or("this class")
                ));
            }
            if self.exotic || piece.exotic {
                return Some("exotic armor takes no other armor's look".to_owned());
            }
            if self.hash == piece.hash {
                return Some("is the piece itself".to_owned());
            }
            return None;
        }
        Some("is not an ornament".to_owned())
    }

    async fn find_by_hashes(
        db: &DatabaseConnection,
        hashes: &[u32],
    ) -> Result<HashMap<u32, Self>, Error> {
        let items = Entity::find()
            .filter(Column::Hash.is_in(hashes.iter().copied().map(i64::from)))
            .all(db)
            .await?;
        Ok(items
            .into_iter()
            .filter_map(|item| Some((u32::try_from(item.hash).ok()?, item)))
            .collect())
    }

    async fn search(
        db: &DatabaseConnection,
        filter: &Filter,
        pagination: &PaginationQuery,
        only: Option<&[u32]>,
    ) -> Result<PageResponse<Summary>, Error> {
        let mut select = Entity::find();
        if let Some(only) = only {
            select = select.filter(Column::Hash.is_in(only.iter().copied().map(i64::from)));
        }
        if let Some(kind) = filter.kind {
            select = select.filter(Column::Kind.eq(kind.as_str()));
        }
        if let Some(class) = filter.class {
            select = select.filter(
                Condition::any()
                    .add(Column::Class.eq(class.as_str()))
                    .add(Column::Class.is_null()),
            );
        }
        if let Some(slot) = filter.slot {
            select = select.filter(Column::Slot.eq(slot.as_str()));
        }
        select = select.filter(Expr::cust(NEWEST_OF_ITS_LOOK));
        if let Some(q) = filter.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
            select = select.filter(Column::Name.like(name_pattern(q)));
        }
        let select = select
            .order_by_asc(Column::Name)
            .order_by_asc(Column::Hash)
            .into_partial_model::<Summary>();
        let page = pagination.page.saturating_sub(1);
        // At least 1: the paginator divides by the page size.
        let page_size = pagination.page_size.max(1);
        let paginator = select.paginate(db, page_size);
        let totals = paginator.num_items_and_pages().await?;
        Ok(PageResponse {
            page: paginator.fetch_page(page).await?,
            meta: PagerMeta {
                page: pagination.page,
                page_size,
                total_pages: totals.number_of_pages,
                total_items: totals.number_of_items,
            },
        })
    }

    async fn replace_all<C>(db: &C, entries: Vec<Entry>) -> Result<(), Error>
    where
        C: ConnectionTrait,
    {
        Entity::delete_many().exec(db).await?;
        let mut rows = entries.into_iter().map(ActiveModel::from).peekable();
        while rows.peek().is_some() {
            let batch: Vec<ActiveModel> = rows.by_ref().take(INSERT_BATCH).collect();
            Entity::insert_many(batch)
                .exec_without_returning(db)
                .await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn source_loses_its_prefix_and_padding() {
        assert_eq!(
            clean_source("Source: Raid: Vault of Glass").as_deref(),
            Some("Raid: Vault of Glass")
        );
        assert_eq!(
            clean_source("  Source:   Eververse \n").as_deref(),
            Some("Eververse")
        );
        assert_eq!(
            clean_source("Complete the quest").as_deref(),
            Some("Complete the quest")
        );
        assert_eq!(clean_source("Source:"), None);
        assert_eq!(clean_source("Source:  "), None);
        assert_eq!(clean_source("  "), None);
        assert_eq!(clean_source(""), None);
    }

    const PLATE: u32 = ARMOR_DYE_CHANNELS[0];
    const WEAPON1: u32 = WEAPON_DYE_CHANNELS[0];
    const WEAPON2: u32 = WEAPON_DYE_CHANNELS[1];

    fn definition(value: serde_json::Value) -> Definition {
        serde_json::from_value(value).expect("valid definition")
    }

    #[test]
    fn places_exotic_weapons_with_weapon_dyes_only() {
        let def = definition(json!({
            "hash": 3_698_448_090_u32,
            "displayProperties": { "name": "Choir of One" },
            "itemType": 3,
            "inventory": { "tierType": 6 },
            "translationBlock": {
                "defaultDyes": [
                    { "dyeHash": 11, "channelHash": WEAPON1 },
                    { "dyeHash": 12, "channelHash": PLATE },
                ],
            },
        }));
        let placement = def.placement().expect("weapons are catalog objects");
        assert_eq!(
            placement,
            Placement {
                kind: Kind::Weapon,
                class: None,
                slot: None,
                exotic: true,
            }
        );
        assert_eq!(def.dye_slots(placement.kind), BTreeMap::from([(11, 0)]));
    }

    #[test]
    fn shaders_map_armor_dyes_but_not_weapon_ones() {
        let def = definition(json!({
            "hash": 1,
            "displayProperties": { "name": "Shader" },
            "plug": { "plugCategoryIdentifier": "shader" },
            "translationBlock": {
                "defaultDyes": [
                    { "dyeHash": 21, "channelHash": WEAPON1 },
                    { "dyeHash": 22, "channelHash": WEAPON2 },
                    { "dyeHash": 23, "channelHash": PLATE },
                ],
            },
        }));
        let placement = def.placement().expect("shader");
        assert_eq!(placement.kind, Kind::Shader);
        assert_eq!(def.dye_slots(placement.kind), BTreeMap::from([(23, 0)]));
    }

    fn armor(name: &str, geometry: &[&str]) -> (Placement, String, serde_json::Value) {
        let placement = Placement {
            kind: Kind::Armor,
            class: Some(Class::Titan),
            slot: Some(Slot::Helmet),
            exotic: false,
        };
        let asset = json!({ "gear": ["g.js"], "content": [{ "geometry": geometry }] });
        (placement, name.to_owned(), asset)
    }

    #[test]
    fn reissues_share_a_look_key_and_other_models_do_not() {
        let key = |(placement, name, asset): (Placement, String, serde_json::Value)| {
            look_key(placement, &name, &asset)
        };
        let original = key(armor("Helm", &["a.tgxm", "b.tgxm"]));
        // The same files in another order, in another content block: same look.
        let (placement, name, _) = armor("Helm", &[]);
        let reordered =
            json!({ "content": [{ "geometry": ["b.tgxm"] }, { "geometry": ["a.tgxm"] }] });
        assert_eq!(look_key(placement, &name, &reordered), original);
        assert_ne!(key(armor("Helm", &["a.tgxm"])), original);
        assert_ne!(key(armor("Other Helm", &["a.tgxm", "b.tgxm"])), original);
        let (mut placement, name, asset) = armor("Helm", &["a.tgxm", "b.tgxm"]);
        placement.slot = Some(Slot::Arms);
        assert_ne!(look_key(placement, &name, &asset), original);
    }

    #[test]
    fn shaders_are_told_apart_by_their_gear_files() {
        let placement = Placement {
            kind: Kind::Shader,
            class: None,
            slot: None,
            exotic: false,
        };
        let key = |gear: &str| look_key(placement, "Dye", &json!({ "gear": [gear] }));
        assert_eq!(key("a.js"), key("a.js"));
        assert_ne!(key("a.js"), key("b.js"));
    }

    #[test]
    fn parses_ornament_categories() {
        assert_eq!(
            ornament_placement("armor_skins_hunter_exotic_head"),
            Some(Placement {
                kind: Kind::Ornament,
                class: Some(Class::Hunter),
                slot: Some(Slot::Helmet),
                exotic: true,
            })
        );
        assert_eq!(
            ornament_placement("armor_skins_shared_head"),
            Some(Placement {
                kind: Kind::Ornament,
                class: None,
                slot: Some(Slot::Helmet),
                exotic: false,
            })
        );
        assert_eq!(
            ornament_placement("armor_skins_warlock_class").and_then(|p| p.slot),
            Some(Slot::ClassItem)
        );
        for ignored in [
            "armor_skins_empty",
            "v300_armor_skins_titan_head",
            "v350_plugs_armor_skins_titan_broken_head0",
            "armor_skins_titan_head0",
        ] {
            assert_eq!(ornament_placement(ignored), None, "{ignored}");
        }
    }
}
