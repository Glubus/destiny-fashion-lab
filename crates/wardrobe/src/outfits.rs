use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    hash::{BuildHasher, RandomState},
    path::Path,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use axum::body::Bytes;
use base64::{Engine, engine::general_purpose::STANDARD};
use dfl_types::guardian::{Body, Class};
use loco_rs::{prelude::*, storage::Storage};
use rand::{Rng, distr::Alphanumeric};
use sea_orm::{
    QuerySelect, SqlErr, TransactionTrait,
    sea_query::{Expr, ExprTrait},
};
use serde::{Deserialize, Serialize};

use super::{
    loadouts_overview::{LookPiece, Weapon, hashes_of, look},
    saved_outfits,
};
use crate::{Error, Field, OutfitError};
use catalog::items::ModelExt as _;
use catalog::items::{self, Kind, Slot};
pub use entities::outfits::{ActiveModel, Column, Entity, Model};
pub type Outfits = Entity;

/// What a list of outfits shows besides their rows, by outfit id (authors
/// by account id): see [`Model::details`].
#[derive(Debug, Default)]
pub struct Details {
    /// [`Model::authors`].
    pub authors: HashMap<i64, String>,
    /// [`Model::looks`].
    pub looks: HashMap<i64, Vec<LookPiece>>,
    /// [`Model::save_counts`].
    pub saves: HashMap<i64, i64>,
}

/// How long a visit counts once: a visitor adds at most one view to an
/// outfit per window.
const VIEW_WINDOW: Duration = Duration::from_secs(3600);
/// Most (visitor, outfit) pairs a [`ViewLedger`] remembers.
const VIEW_LEDGER_CAP: usize = 50_000;
/// Furthest gallery page a client may ask for: far past any real one, and
/// small enough that its offset cannot overflow.
pub const MAX_PAGE: u64 = 10_000;
/// Most outfits a list returns at once, whoever asks.
const LIST_MAX_PAGE_SIZE: u64 = 100;

/// Who looked at which outfit lately, so that a visitor adds at most one
/// view to an outfit per hour and looping on a page cannot pump `popular`.
/// Lives in memory (a restart forgets, which only allows one more view) and
/// is bounded: when it is full of pairs still inside their hour, further
/// visitors count nothing until some expire.
#[derive(Debug, Default)]
pub struct ViewLedger {
    seen: Mutex<HashMap<(u64, i64), Instant>>,
    /// Keyed per process: visitors are remembered as hashes of who they
    /// are, never as the IPs or ids themselves.
    hasher: RandomState,
}

impl ViewLedger {
    /// Whether a visit of `visitor` (any stable description of them: an
    /// account, an IP) to the outfit with this `outfit` id is a new view,
    /// which it then counts as seen.
    #[must_use]
    pub fn admit(&self, visitor: &str, outfit: i64) -> bool {
        self.admit_at(visitor, outfit, Instant::now())
    }

    fn admit_at(&self, visitor: &str, outfit: i64, now: Instant) -> bool {
        let key = (self.hasher.hash_one(visitor), outfit);
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        if seen
            .get(&key)
            .is_some_and(|at| now.saturating_duration_since(*at) < VIEW_WINDOW)
        {
            return false;
        }
        if seen.len() >= VIEW_LEDGER_CAP && !seen.contains_key(&key) {
            seen.retain(|_, at| now.saturating_duration_since(*at) < VIEW_WINDOW);
            if seen.len() >= VIEW_LEDGER_CAP {
                return false;
            }
        }
        seen.insert(key, now);
        true
    }
}

/// Whether `c` is a control character or one that hides or reorders the
/// text around it: bidi marks, overrides and isolates, the line and
/// paragraph separators, the zero-width space, the word joiner and the
/// byte order mark.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061C}'
                | '\u{200B}'
                | '\u{200E}'
                | '\u{200F}'
                | '\u{2028}'..='\u{202E}'
                | '\u{2060}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

/// An outfit name as stored: without control and bidi-override characters,
/// trimmed.
#[must_use]
pub fn clean_name(raw: &str) -> String {
    raw.chars()
        .filter(|c| !is_hidden(*c))
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Length of a share code: 62^8 ≈ 2·10^14 codes.
const CODE_LEN: usize = 8;
/// Inserts attempted before giving up on drawing an unused code.
const CODE_ATTEMPTS: usize = 3;
/// Longest outfit name, in characters.
const NAME_MAX_CHARS: usize = 64;
/// Most bones a pose may turn (the skeleton has 72).
const POSE_MAX_BONES: usize = 128;
/// Longest bone name, in bytes.
const BONE_NAME_MAX: usize = 48;
/// Largest joint angle, in degrees either way.
const ANGLE_LIMIT: f64 = 360.0;
/// Size of a preview image, in pixels: the `og:image` format.
pub const IMAGE_SIZE: (usize, usize) = (1200, 630);
/// Largest preview image, in bytes.
pub const IMAGE_MAX_BYTES: usize = 512 * 1024;
/// Storage folder of the preview images.
const IMAGE_FOLDER: &str = "outfit-images";

/// A WebP preview of an outfit, checked: a complete WebP file of exactly
/// [`IMAGE_SIZE`], at most [`IMAGE_MAX_BYTES`].
#[derive(Debug, Clone)]
pub struct PreviewImage(Bytes);

impl PreviewImage {
    /// Reads the base64 (standard alphabet, no data-URL prefix) WebP the
    /// editor posts. The header is read, not the pixels: a client can send
    /// any picture of the right format, and it only ever shows up as the
    /// outfit's preview.
    ///
    /// # Errors
    /// A message for the client when the data is not base64, too large, not
    /// a complete WebP file, or of another size.
    pub fn from_base64(data: &str) -> std::result::Result<Self, OutfitError> {
        // Base64 inflates by 4/3: refuse before decoding what cannot fit.
        if data.len() > IMAGE_MAX_BYTES.div_ceil(3) * 4 {
            return Err(OutfitError::ImageTooLarge {
                max: IMAGE_MAX_BYTES,
            });
        }
        let bytes = STANDARD.decode(data).map_err(OutfitError::ImageNotBase64)?;
        if bytes.len() > IMAGE_MAX_BYTES {
            return Err(OutfitError::ImageTooLarge {
                max: IMAGE_MAX_BYTES,
            });
        }
        // RIFF header: its length counts every byte after it, so a cut
        // file shows.
        let complete = bytes.starts_with(b"RIFF")
            && bytes.get(8..12) == Some(b"WEBP")
            && bytes
                .get(4..8)
                .and_then(|length| <[u8; 4]>::try_from(length).ok())
                .is_some_and(|length| u32::from_le_bytes(length) as usize == bytes.len() - 8);
        if !complete
            || !matches!(
                imagesize::image_type(&bytes),
                Ok(imagesize::ImageType::Webp)
            )
        {
            return Err(OutfitError::ImageNotWebp);
        }
        let size = imagesize::blob_size(&bytes).map_err(OutfitError::ImageUnreadable)?;
        if (size.width, size.height) != IMAGE_SIZE {
            return Err(OutfitError::ImageSize {
                width: size.width,
                height: size.height,
                expected: IMAGE_SIZE,
            });
        }
        Ok(Self(bytes.into()))
    }
}

/// Gallery order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    /// Newest first.
    #[default]
    Recent,
    /// Most viewed first.
    Popular,
}

/// Gallery filters.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::IntoParams))]
#[cfg_attr(feature = "openapi", into_params(parameter_in = Query))]
pub struct Filter {
    /// Gallery order, newest first by default.
    #[serde(default)]
    pub sort: Sort,
    /// Only the listed outfits of this creator, by account id (the `author_id` of an outfit).
    pub author: Option<i64>,
    /// Only outfits of this class.
    pub class: Option<Class>,
}

/// Outfit format version 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct V1;

impl TryFrom<u8> for V1 {
    type Error = OutfitError;

    fn try_from(v: u8) -> std::result::Result<Self, Self::Error> {
        if v == 1 {
            Ok(Self)
        } else {
            Err(OutfitError::UnsupportedVersion(v))
        }
    }
}

impl From<V1> for u8 {
    fn from(_: V1) -> Self {
        1
    }
}

/// What a slot wears: the armor piece, and optionally an ornament over it
/// and a shader.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct Piece {
    /// Hash of an armor piece of the outfit's class and of this slot.
    #[cfg_attr(feature = "openapi", schema(format = Int64))]
    pub item: u32,
    /// Hash of an ornament that fits this slot and class (or is shared).
    #[cfg_attr(feature = "openapi", schema(format = Int64))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ornament: Option<u32>,
    /// Hash of a shader.
    #[cfg_attr(feature = "openapi", schema(format = Int64))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader: Option<u32>,
}

/// The weapon in the guardian's hand, and optionally its shader.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct WeaponPiece {
    /// Hash of a weapon.
    #[cfg_attr(feature = "openapi", schema(format = Int64))]
    pub item: u32,
    /// Hash of a shader.
    #[cfg_attr(feature = "openapi", schema(format = Int64))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader: Option<u32>,
}

/// Joint angles in degrees by skeleton bone name (`b_l_forearm`, …), as
/// the viewer applies them. `f64` so that stored angles read back as the
/// editor wrote them (an `f32` widened on output gains digits).
pub type PoseAngles = BTreeMap<String, [f64; 3]>;

/// The stored outfit, format v1. Every slot is optional; without a
/// weapon the guardian holds the editor's default one, without a pose it
/// stands in its class's pose (an empty pose is the skeleton's rest pose).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct Payload {
    /// Format version: always `1`.
    #[cfg_attr(feature = "openapi", schema(value_type = u8, minimum = 1, maximum = 1, example = 1))]
    pub v: V1,
    pub class: Class,
    /// Body morphology.
    pub body: Body,
    /// What each armor slot wears; an empty slot is left out.
    #[serde(default)]
    pub slots: BTreeMap<Slot, Piece>,
    /// The weapon in hand; without it the guardian holds the editor's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weapon: Option<WeaponPiece>,
    /// Joint angles in degrees `[x, y, z]` (at most 360 either way, at most
    /// 128 bones) by skeleton bone name (`b_head`, `b_r_forearm`, …).
    /// Without it the guardian stands in the class's pose.
    #[cfg_attr(feature = "openapi", schema(value_type = Option<BTreeMap<String, [f64; 3]>>))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose: Option<PoseAngles>,
    /// An animation the guardian plays instead of `pose`, by id: one of the
    /// editor's (`dfl_types::motion::Animation`). The API document lists them.
    #[cfg_attr(feature = "openapi", schema(example = "wave"))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<String>,
}

/// Why an outfit was refused: the rule it breaks in each [`Field`], one per
/// field (a later one replaces an earlier one of the same field).
#[derive(Debug, Default)]
pub struct Problems(BTreeMap<Field, OutfitError>);

impl Problems {
    /// Notes a broken rule, in the field it is about.
    pub fn insert(&mut self, error: OutfitError) {
        self.0.insert(error.field(), error);
    }

    /// No rule is broken.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The broken rules, by field.
    pub fn iter(&self) -> impl Iterator<Item = &OutfitError> {
        self.0.values()
    }

    /// The `errors` map of a `422`: the field's name and why, in words.
    #[must_use]
    pub fn into_fields(self) -> BTreeMap<String, String> {
        self.0
            .into_iter()
            .map(|(field, error)| (field.to_string(), error.to_string()))
            .collect()
    }
}

/// An outfit to save, as posted by the editor.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct NewOutfit {
    /// 1 to 64 characters.
    #[cfg_attr(feature = "openapi", schema(example = "Frost"))]
    pub name: String,
    pub payload: Payload,
    /// Shows the outfit in the gallery. Defaults to `false`.
    #[serde(default)]
    pub listed: bool,
    /// Preview image: base64 (standard alphabet, no `data:` prefix) of a
    /// WebP file of exactly 1200×630 pixels, at most 512 KiB.
    #[cfg_attr(feature = "openapi", schema(format = Byte))]
    #[serde(default)]
    pub image: Option<String>,
}

impl NewOutfit {
    /// The preview image, checked.
    ///
    /// # Errors
    /// What is wrong with the image, see [`PreviewImage::from_base64`].
    pub fn preview(&self) -> std::result::Result<Option<PreviewImage>, OutfitError> {
        self.image
            .as_deref()
            .map(PreviewImage::from_base64)
            .transpose()
    }

    /// The name as stored, see [`clean_name`].
    #[must_use]
    pub fn clean_name(&self) -> String {
        clean_name(&self.name)
    }

    /// Checks the name (once cleaned, see [`clean_name`]: not blank, at most
    /// [`NAME_MAX_CHARS`]) and the payload, see [`Payload::problems`].
    ///
    /// # Errors
    /// Database errors.
    pub async fn problems(&self, db: &DatabaseConnection) -> Result<Problems, Error> {
        let mut problems = self.payload.problems(db).await?;
        let name = self.clean_name();
        if name.is_empty() {
            problems.insert(OutfitError::NameEmpty);
        } else if name.chars().count() > NAME_MAX_CHARS {
            problems.insert(OutfitError::NameTooLong {
                max: NAME_MAX_CHARS,
            });
        }
        Ok(problems)
    }
}

impl Payload {
    /// Checks every slot against the catalog: the item is armor of the
    /// outfit's class and of this slot; the ornament fits this slot and
    /// class (or is shared), and an exotic ornament needs an exotic item;
    /// the shader is a shader. The weapon is a weapon and its shader a
    /// shader; the pose turns at most [`POSE_MAX_BONES`] bones with
    /// well-formed names, by finite angles within ±[`ANGLE_LIMIT`]; the
    /// animation is one the editor plays. The same rules for an outfit that
    /// is saved and for one a share link holds.
    ///
    /// # Errors
    /// Database errors.
    pub async fn problems(&self, db: &DatabaseConnection) -> Result<Problems, Error> {
        let mut problems = Problems::default();
        let catalog = items::Model::find_by_hashes(db, &self.hashes()).await?;
        for (&slot, piece) in &self.slots {
            if let Err(problem) = self.check_piece(slot, piece, &catalog) {
                problems.insert(problem);
            }
        }
        if let Some(weapon) = &self.weapon
            && let Err(problem) = check_weapon(weapon, &catalog)
        {
            problems.insert(problem);
        }
        if let Some(pose) = &self.pose
            && let Err(problem) = check_pose(pose)
        {
            problems.insert(problem);
        }
        if let Some(animation) = &self.animation
            && dfl_types::motion::Animation::find(animation).is_none()
        {
            // The id is not echoed: it may be any length.
            problems.insert(OutfitError::UnknownAnimation);
        }
        Ok(problems)
    }

    fn hashes(&self) -> Vec<u32> {
        let weapon = self.weapon.iter().flat_map(|w| [Some(w.item), w.shader]);
        self.slots
            .values()
            .flat_map(|p| [Some(p.item), p.ornament, p.shader])
            .chain(weapon)
            .flatten()
            .collect()
    }

    fn check_piece(
        &self,
        slot: Slot,
        piece: &Piece,
        catalog: &HashMap<u32, items::Model>,
    ) -> std::result::Result<(), OutfitError> {
        let field = Field::Slot(slot);
        let find = |hash: u32, kind: Kind| find_kind(catalog, field, hash, kind);

        let item = find(piece.item, Kind::Armor)?;
        if item.class.as_deref() != Some(self.class.as_str())
            || item.slot.as_deref() != Some(slot.as_str())
        {
            return Err(OutfitError::ItemMisfit {
                slot,
                item: piece.item,
                class: self.class,
            });
        }
        if let Some(hash) = piece.ornament {
            let ornament = catalog
                .get(&hash)
                .ok_or(OutfitError::UnknownItem { field, hash })?;
            if let Some(misfit) = ornament.ornament_misfit(item) {
                return Err(OutfitError::OrnamentMisfit { slot, hash, misfit });
            }
        }
        if let Some(hash) = piece.shader {
            find(hash, Kind::Shader)?;
        }
        Ok(())
    }
}

fn find_kind(
    catalog: &HashMap<u32, items::Model>,
    field: Field,
    hash: u32,
    kind: Kind,
) -> std::result::Result<&items::Model, OutfitError> {
    match catalog.get(&hash) {
        Some(item) if item.kind == kind.as_str() => Ok(item),
        Some(_) => Err(OutfitError::WrongKind {
            field,
            hash,
            expected: kind.as_str(),
        }),
        None => Err(OutfitError::UnknownItem { field, hash }),
    }
}

fn check_weapon(
    weapon: &WeaponPiece,
    catalog: &HashMap<u32, items::Model>,
) -> std::result::Result<(), OutfitError> {
    find_kind(catalog, Field::Weapon, weapon.item, Kind::Weapon)?;
    if let Some(shader) = weapon.shader {
        find_kind(catalog, Field::Weapon, shader, Kind::Shader)?;
    }
    Ok(())
}

fn check_pose(pose: &PoseAngles) -> std::result::Result<(), OutfitError> {
    if pose.len() > POSE_MAX_BONES {
        return Err(OutfitError::PoseTooManyBones {
            max: POSE_MAX_BONES,
        });
    }
    for (bone, angles) in pose {
        let well_formed = bone.starts_with("b_")
            && bone.len() <= BONE_NAME_MAX
            && bone
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if !well_formed {
            return Err(OutfitError::BoneName { bone: bone.clone() });
        }
        if !angles
            .iter()
            .all(|a| a.is_finite() && a.abs() <= ANGLE_LIMIT)
        {
            return Err(OutfitError::AngleLimit {
                bone: bone.clone(),
                limit: ANGLE_LIMIT,
            });
        }
    }
    Ok(())
}

/// `pagination` with its page within `1..=`[`MAX_PAGE`] and its size within
/// `1..=`[`LIST_MAX_PAGE_SIZE`]: a page far past the end is an empty one, and
/// the offset cannot overflow.
fn bounded(pagination: &query::PaginationQuery) -> query::PaginationQuery {
    query::PaginationQuery {
        page: pagination.page.clamp(1, MAX_PAGE),
        page_size: pagination.page_size.clamp(1, LIST_MAX_PAGE_SIZE),
    }
}

fn new_code() -> String {
    rand::rng()
        .sample_iter(Alphanumeric)
        .take(CODE_LEN)
        .map(char::from)
        .collect()
}

/// What the outfits table can do beyond what sea-orm gives [`Model`]. A trait,
/// because the entity lives in the `entities` crate and an inherent `impl` of
/// it cannot.
#[allow(async_fn_in_trait)]
pub trait ModelExt: Sized {
    /// # Errors
    /// `Error::NotFound` when no outfit has this code.
    async fn find_by_code(db: &DatabaseConnection, code: &str) -> Result<Self, Error>;

    /// Like [`Self::find_by_code`], for a page view by `visitor` (see
    /// [`ViewLedger::admit`]): counts it unless the visitor already added a
    /// view to this outfit within the hour. An unknown code leaves no trace
    /// in the ledger.
    ///
    /// # Errors
    /// `Error::NotFound` when no outfit has this code.
    async fn find_and_count_view(
        db: &DatabaseConnection,
        code: &str,
        ledger: &ViewLedger,
        visitor: &str,
    ) -> Result<Self, Error>;

    /// How many outfits `owner` keeps, listed or not.
    ///
    /// # Errors
    /// Database errors.
    async fn count_owned(db: &DatabaseConnection, owner: i64) -> Result<u64, Error>;

    /// Counts a run of "Wear in game" of the outfit with this `code`; an
    /// unknown code counts nothing.
    ///
    /// # Errors
    /// Database errors.
    async fn count_wear(db: &DatabaseConnection, code: &str) -> Result<(), Error>;

    /// How many accounts saved each of `outfits`, by outfit id; an outfit
    /// nobody saved is absent.
    ///
    /// # Errors
    /// Database errors.
    async fn save_counts(
        db: &DatabaseConnection,
        outfits: &[Self],
    ) -> Result<HashMap<i64, i64>, Error>;

    /// How many accounts saved it.
    ///
    /// # Errors
    /// Database errors.
    async fn save_count(&self, db: &DatabaseConnection) -> Result<i64, Error>;

    /// One page of the outfits listed in the gallery.
    ///
    /// # Errors
    /// Database errors.
    async fn list(
        db: &DatabaseConnection,
        filter: &Filter,
        pagination: &query::PaginationQuery,
    ) -> Result<query::PageResponse<Self>, Error>;

    /// One page of every outfit `owner` saved while signed in, listed or
    /// not, the newest first.
    ///
    /// # Errors
    /// Database errors.
    async fn list_owned(
        db: &DatabaseConnection,
        owner: i64,
        pagination: &query::PaginationQuery,
    ) -> Result<query::PageResponse<Self>, Error>;

    /// The share codes of everything `owner` saved while signed in, the
    /// newest first, for a page to know which outfits are theirs.
    ///
    /// # Errors
    /// Database errors.
    async fn codes_owned(db: &DatabaseConnection, owner: i64) -> Result<Vec<String>, Error>;

    /// Deletes the outfit, the favorites that point at it and its preview
    /// image. The image goes last and best effort: one that is already gone
    /// is fine, and one that cannot be removed leaves a file nothing refers
    /// to, which is not worth failing a deletion that happened.
    ///
    /// # Errors
    /// Database errors.
    async fn remove(self, db: &DatabaseConnection, storage: &Storage) -> Result<(), Error>;

    /// Bungie names of the accounts that saved `outfits`, by account id.
    ///
    /// # Errors
    /// Database errors.
    async fn authors(
        db: &DatabaseConnection,
        outfits: &[Self],
    ) -> Result<HashMap<i64, String>, Error>;

    /// What each of `outfits` visibly wears, armor only (a card is about the
    /// fashion, not the gun), by outfit id, computed from the payloads. A
    /// payload the server cannot read has an empty look.
    ///
    /// # Errors
    /// Database errors.
    async fn looks(
        db: &DatabaseConnection,
        outfits: &[Self],
    ) -> Result<HashMap<i64, Vec<LookPiece>>, Error>;

    /// What a list of `outfits` shows besides their rows.
    ///
    /// # Errors
    /// Database errors.
    async fn details(db: &DatabaseConnection, outfits: &[Self]) -> Result<Details, Error>;

    /// Bungie name of the account that saved it, if one did.
    ///
    /// # Errors
    /// Database errors.
    async fn author(&self, db: &DatabaseConnection) -> Result<Option<String>, Error>;

    /// Where the preview image is stored, when there is one.
    #[must_use]
    fn image_path(&self) -> Option<&Path>;

    /// The preview image's WebP bytes.
    ///
    /// # Errors
    /// `Error::NotFound` when the outfit has no image, or the
    /// storage error.
    async fn image(&self, storage: &Storage) -> Result<Vec<u8>, Error>;

    /// Saves an outfit already checked by [`NewOutfit::problems`] (and its
    /// `image` by [`NewOutfit::preview`]) under a fresh random code, as
    /// account `owner`'s: every stored outfit has an owner. The name is
    /// stored cleaned, see [`clean_name`]. The
    /// unique index on `code` settles collisions: a taken code is redrawn.
    /// If the image cannot be stored the outfit is not kept.
    ///
    /// # Errors
    /// Database or storage errors, or `Error::AlreadyExists` if
    /// every drawn code was taken.
    async fn create(
        db: &DatabaseConnection,
        storage: &Storage,
        outfit: &NewOutfit,
        image: Option<&PreviewImage>,
        owner: i64,
    ) -> Result<Self, Error>;
}

impl ModelExt for Model {
    async fn find_by_code(db: &DatabaseConnection, code: &str) -> Result<Self, Error> {
        Entity::find()
            .filter(Column::Code.eq(code))
            .one(db)
            .await?
            .ok_or(Error::NotFound)
    }

    async fn find_and_count_view(
        db: &DatabaseConnection,
        code: &str,
        ledger: &ViewLedger,
        visitor: &str,
    ) -> Result<Self, Error> {
        let outfit = Self::find_by_code(db, code).await?;
        if ledger.admit(visitor, outfit.id) {
            Entity::update_many()
                .col_expr(Column::Views, Expr::col(Column::Views).add(1))
                .filter(Column::Id.eq(outfit.id))
                .exec(db)
                .await?;
        }
        Ok(outfit)
    }

    async fn count_owned(db: &DatabaseConnection, owner: i64) -> Result<u64, Error> {
        Ok(Entity::find()
            .filter(Column::OwnerId.eq(owner))
            .count(db)
            .await?)
    }

    async fn count_wear(db: &DatabaseConnection, code: &str) -> Result<(), Error> {
        Entity::update_many()
            .col_expr(Column::Wears, Expr::col(Column::Wears).add(1))
            .filter(Column::Code.eq(code))
            .exec(db)
            .await?;
        Ok(())
    }

    async fn save_counts(
        db: &DatabaseConnection,
        outfits: &[Self],
    ) -> Result<HashMap<i64, i64>, Error> {
        if outfits.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(saved_outfits::Entity::find()
            .select_only()
            .column(saved_outfits::Column::OutfitId)
            .column_as(saved_outfits::Column::Id.count(), "saves")
            .filter(saved_outfits::Column::OutfitId.is_in(outfits.iter().map(|o| o.id)))
            .group_by(saved_outfits::Column::OutfitId)
            .into_tuple::<(i64, i64)>()
            .all(db)
            .await?
            .into_iter()
            .collect())
    }

    async fn save_count(&self, db: &DatabaseConnection) -> Result<i64, Error> {
        Ok(Self::save_counts(db, std::slice::from_ref(self))
            .await?
            .get(&self.id)
            .copied()
            .unwrap_or(0))
    }

    async fn list(
        db: &DatabaseConnection,
        filter: &Filter,
        pagination: &query::PaginationQuery,
    ) -> Result<query::PageResponse<Self>, Error> {
        let mut select = Entity::find().filter(Column::Listed.eq(true));
        if let Some(author) = filter.author {
            select = select.filter(Column::OwnerId.eq(author));
        }
        if let Some(class) = filter.class {
            select = select.filter(Column::Class.eq(class.as_str()));
        }
        let select = match filter.sort {
            Sort::Recent => select,
            Sort::Popular => select.order_by_desc(Column::Views),
        };
        let select = select
            .order_by_desc(Column::CreatedAt)
            .order_by_desc(Column::Id);
        crate::page::fetch(db, select, &bounded(pagination)).await
    }

    async fn list_owned(
        db: &DatabaseConnection,
        owner: i64,
        pagination: &query::PaginationQuery,
    ) -> Result<query::PageResponse<Self>, Error> {
        let select = Entity::find()
            .filter(Column::OwnerId.eq(owner))
            .order_by_desc(Column::CreatedAt)
            .order_by_desc(Column::Id);
        crate::page::fetch(db, select, &bounded(pagination)).await
    }

    async fn codes_owned(db: &DatabaseConnection, owner: i64) -> Result<Vec<String>, Error> {
        Ok(Entity::find()
            .select_only()
            .column(Column::Code)
            .filter(Column::OwnerId.eq(owner))
            .order_by_desc(Column::CreatedAt)
            .order_by_desc(Column::Id)
            .into_tuple()
            .all(db)
            .await?)
    }

    async fn remove(self, db: &DatabaseConnection, storage: &Storage) -> Result<(), Error> {
        let transaction = db.begin().await?;
        saved_outfits::Entity::delete_many()
            .filter(saved_outfits::Column::OutfitId.eq(self.id))
            .exec(&transaction)
            .await?;
        Entity::delete_by_id(self.id).exec(&transaction).await?;
        transaction.commit().await?;
        if let Some(path) = self.image_path() {
            match storage.exists(path).await {
                Ok(false) => {}
                Ok(true) => {
                    if let Err(error) = storage.delete(path).await {
                        tracing::warn!(%error, code = %self.code, "outfit image not deleted");
                    }
                }
                Err(error) => {
                    tracing::warn!(%error, code = %self.code, "outfit image not deleted");
                }
            }
        }
        Ok(())
    }

    async fn authors(
        db: &DatabaseConnection,
        outfits: &[Self],
    ) -> Result<HashMap<i64, String>, Error> {
        let ids: BTreeSet<i64> = outfits.iter().filter_map(|o| o.owner_id).collect();
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(accounts::Entity::find()
            .filter(accounts::Column::Id.is_in(ids))
            .all(db)
            .await?
            .into_iter()
            .map(|account| (account.id, account.display_name))
            .collect())
    }

    async fn looks(
        db: &DatabaseConnection,
        outfits: &[Self],
    ) -> Result<HashMap<i64, Vec<LookPiece>>, Error> {
        let payloads: Vec<(i64, Payload)> = outfits
            .iter()
            .filter_map(|o| Some((o.id, serde_json::from_value(o.payload.clone()).ok()?)))
            .collect();
        let hashes: Vec<u32> = payloads
            .iter()
            .flat_map(|(_, payload)| hashes_of(payload, Weapon::Left))
            .collect();
        let catalog = items::Model::find_summaries(db, &hashes).await?;
        Ok(payloads
            .into_iter()
            .map(|(id, payload)| (id, look(&payload, &catalog, Weapon::Left, &BTreeSet::new())))
            .collect())
    }

    async fn details(db: &DatabaseConnection, outfits: &[Self]) -> Result<Details, Error> {
        Ok(Details {
            authors: Self::authors(db, outfits).await?,
            looks: Self::looks(db, outfits).await?,
            saves: Self::save_counts(db, outfits).await?,
        })
    }

    async fn author(&self, db: &DatabaseConnection) -> Result<Option<String>, Error> {
        Ok(Self::authors(db, std::slice::from_ref(self))
            .await?
            .into_values()
            .next())
    }

    fn image_path(&self) -> Option<&Path> {
        self.image_key.as_deref().map(Path::new)
    }

    async fn image(&self, storage: &Storage) -> Result<Vec<u8>, Error> {
        let path = self.image_path().ok_or(Error::NotFound)?;
        storage.download(path).await.map_err(Error::Image)
    }

    async fn create(
        db: &DatabaseConnection,
        storage: &Storage,
        outfit: &NewOutfit,
        image: Option<&PreviewImage>,
        owner: i64,
    ) -> Result<Self, Error> {
        let payload = serde_json::to_value(&outfit.payload)?;
        let name = outfit.clean_name();
        for _ in 0..CODE_ATTEMPTS {
            let code = new_code();
            let row = ActiveModel {
                image_key: ActiveValue::Set(image.map(|_| format!("{IMAGE_FOLDER}/{code}.webp"))),
                code: ActiveValue::Set(code),
                name: ActiveValue::Set(name.clone()),
                payload: ActiveValue::Set(payload.clone()),
                owner_id: ActiveValue::Set(Some(owner)),
                listed: ActiveValue::Set(outfit.listed),
                class: ActiveValue::Set(outfit.payload.class.as_str().to_owned()),
                body: ActiveValue::Set(outfit.payload.body.as_str().to_owned()),
                ..Default::default()
            };
            let created = match row.insert(db).await {
                Err(err) if matches!(err.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) => {
                    continue;
                }
                result => result?,
            };
            if let (Some(image), Some(path)) = (image, created.image_path())
                && let Err(error) = storage.upload(path, &image.0).await
            {
                created.delete(db).await?;
                return Err(Error::Image(error));
            }
            return Ok(created);
        }
        Err(Error::AlreadyExists)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_visitor_adds_one_view_per_outfit_and_hour() {
        let ledger = ViewLedger::default();
        let start = Instant::now();
        assert!(ledger.admit_at("account:1", 7, start));
        // Looping on the page, or on another outfit, or as someone else.
        assert!(!ledger.admit_at("account:1", 7, start + Duration::from_secs(1)));
        assert!(!ledger.admit_at("account:1", 7, start + VIEW_WINDOW - Duration::from_secs(1)));
        assert!(ledger.admit_at("account:1", 8, start));
        assert!(ledger.admit_at("account:2", 7, start));
        // The hour is over: the next visit is a new view.
        assert!(ledger.admit_at("account:1", 7, start + VIEW_WINDOW));
    }

    #[test]
    fn a_full_ledger_forgets_the_expired_and_counts_nothing_else() {
        let ledger = ViewLedger::default();
        let start = Instant::now();
        for outfit in 0..VIEW_LEDGER_CAP as i64 {
            assert!(ledger.admit_at("a", outfit, start));
        }
        // Everything is still inside its hour: nothing new is remembered.
        let soon = start + Duration::from_secs(60);
        assert!(!ledger.admit_at("b", 0, soon));
        assert!(!ledger.admit_at("a", 0, soon));
        // Once the hour is over the table makes room again.
        assert!(ledger.admit_at("b", 0, start + VIEW_WINDOW));
    }

    #[test]
    fn names_lose_control_and_bidi_characters() {
        assert_eq!(clean_name("  Frost\u{202E}gpj.exe\u{0}\n "), "Frostgpj.exe");
        assert_eq!(clean_name("\u{2066}a\u{2069}\u{200F}b\u{FEFF}"), "ab");
        // Letters, emoji and joined emoji stay.
        assert_eq!(clean_name("Été 🔥 👨‍👩‍👧"), "Été 🔥 👨‍👩‍👧");
        assert_eq!(clean_name("\u{202E}\u{200B} \t"), "");
    }
}
