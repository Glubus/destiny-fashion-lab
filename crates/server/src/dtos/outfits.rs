use sea_orm::prelude::DateTimeWithTimeZone;
use serde::{Deserialize, Serialize};

use super::common::Page;

use dfl_types::{gallery, my_outfits, query};
use wardrobe::{
    loadouts_overview::{LookPiece, LookSlot},
    outfits,
};

/// Answer to a successful creation: the share code.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CreatedOutfit {
    /// The outfit's page is `/o/{code}`.
    #[schema(example = "AbCd1234")]
    pub code: String,
}

/// The bytes of a WebP preview image, as a schema for the API document.
pub struct PreviewWebp;

impl utoipa::PartialSchema for PreviewWebp {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        use utoipa::openapi::schema::{KnownFormat, ObjectBuilder, SchemaFormat, Type};
        ObjectBuilder::new()
            .schema_type(Type::String)
            .format(Some(SchemaFormat::KnownFormat(KnownFormat::Binary)))
            .into()
    }
}

impl utoipa::ToSchema for PreviewWebp {}

/// An outfit with its payload.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OutfitResponse {
    #[schema(example = "AbCd1234")]
    pub code: String,
    #[schema(example = "Frost")]
    pub name: String,
    #[schema(value_type = wardrobe::outfits::Payload)]
    pub payload: serde_json::Value,
    pub views: i64,
    /// Accounts that saved it to their favorites.
    pub saves: i64,
    /// Runs of "Wear in game" started from it that Bungie let through.
    pub wears: i64,
    pub listed: bool,
    /// Path of the preview image on this server, `null` without one.
    #[schema(example = "/api/outfits/AbCd1234/image")]
    pub image: Option<String>,
    /// Bungie name of whoever saved it signed in, `null` otherwise.
    #[schema(example = "Osef")]
    pub author: Option<String>,
    /// Account id of that author, `null` without one. `GET /api/outfits?author=` lists
    /// their listed outfits.
    #[schema(example = 42)]
    pub author_id: Option<i64>,
    #[schema(value_type = String, format = DateTime)]
    pub created_at: DateTimeWithTimeZone,
}

/// Where DIM opens an outfit's fashion.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DimLink {
    /// DIM's loadout import page, holding a loadout with no items: for each armor slot, the ornament and shader the outfit puts there.
    /// Applying it in DIM changes the look of the equipped armor, never the armor.
    #[schema(
        example = "https://app.destinyitemmanager.com/loadouts?loadout=%7B%22id%22%3A%22d2fl%22%7D"
    )]
    pub url: String,
}

/// An outfit in the gallery, without its payload.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OutfitSummary {
    #[schema(example = "AbCd1234")]
    pub code: String,
    #[schema(example = "Frost")]
    pub name: String,
    /// `titan`, `hunter` or `warlock`.
    pub class: String,
    /// `male` or `female`.
    pub body: String,
    pub views: i64,
    /// Accounts that saved it to their favorites.
    pub saves: i64,
    /// Runs of "Wear in game" started from it that Bungie let through.
    pub wears: i64,
    /// Path of the preview image on this server, `null` without one.
    #[schema(example = "/api/outfits/AbCd1234/image")]
    pub image: Option<String>,
    /// Bungie name of whoever saved it signed in, `null` otherwise.
    #[schema(example = "Osef")]
    pub author: Option<String>,
    /// Account id of that author, `null` without one. `GET /api/outfits?author=` lists
    /// their listed outfits.
    #[schema(example = 42)]
    pub author_id: Option<i64>,
    /// What the guardian visibly wears, for a preview: the pieces in slot
    /// order, then the weapon. Each carries its catalog `hash`.
    pub look: Vec<LookPiece>,
    #[schema(value_type = String, format = DateTime)]
    pub created_at: DateTimeWithTimeZone,
}

/// An outfit of the signed-in account, listed or not.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct MyOutfitSummary {
    #[serde(flatten)]
    pub outfit: OutfitSummary,
    /// Whether the gallery shows it.
    pub listed: bool,
}

impl MyOutfitSummary {
    /// `details` as for [`OutfitSummary::new`].
    #[must_use]
    pub fn new(outfit: outfits::Model, details: &mut outfits::Details) -> Self {
        Self {
            listed: outfit.listed,
            outfit: OutfitSummary::new(outfit, details),
        }
    }
}

const fn slot_name(slot: LookSlot) -> &'static str {
    match slot {
        LookSlot::Helmet => "helmet",
        LookSlot::Arms => "arms",
        LookSlot::Chest => "chest",
        LookSlot::Legs => "legs",
        LookSlot::ClassItem => "class_item",
        LookSlot::Weapon => "weapon",
    }
}

/// A piece of an outfit's look, as the app reads it. A Destiny 1 piece and
/// its shader carry no hash: the app tests the hashes against what the
/// visitor owns in Destiny 2, where they are not.
#[must_use]
pub fn piece(piece: LookPiece) -> gallery::Piece {
    let ownable = piece.game == dfl_types::game::Game::Destiny2;
    gallery::Piece {
        slot: Some(slot_name(piece.slot).to_owned()),
        name: piece.name,
        icon: piece.icon,
        hash: piece.hash.filter(|_| ownable),
        gone: piece.gone,
        shader: piece.shader.map(|shader| gallery::Swatch {
            name: shader.name,
            icon: shader.icon,
            hash: ownable.then_some(shader.hash),
        }),
    }
}

impl From<OutfitSummary> for gallery::GalleryEntry {
    fn from(outfit: OutfitSummary) -> Self {
        Self {
            code: outfit.code,
            name: outfit.name,
            class: outfit.class,
            body: outfit.body,
            views: outfit.views.unsigned_abs(),
            saves: outfit.saves.unsigned_abs(),
            wears: outfit.wears.unsigned_abs(),
            image: outfit.image,
            author: outfit.author,
            author_id: outfit.author_id,
            look: outfit.look.into_iter().map(piece).collect(),
        }
    }
}

/// A page of the gallery, as the app reads it.
#[must_use]
pub fn gallery_page(page: Page<OutfitSummary>) -> gallery::GalleryPage {
    gallery::GalleryPage {
        items: page.items.into_iter().map(Into::into).collect(),
        page: page.page,
        total_pages: page.total_pages,
        total_items: page.total_items,
    }
}

/// A page of the visitor's own outfits, as the app reads it.
#[must_use]
pub fn my_outfits_page(page: Page<MyOutfitSummary>) -> my_outfits::MyOutfitsPage {
    my_outfits::MyOutfitsPage {
        items: page
            .items
            .into_iter()
            .map(|mine| my_outfits::MyOutfit {
                listed: mine.listed,
                entry: mine.outfit.into(),
            })
            .collect(),
        page: page.page,
        total_pages: page.total_pages,
        total_items: page.total_items,
    }
}

/// `value` as another type with the same JSON: the contract types of
/// `dfl-types` and the domain's own. For what the server sends; a mismatch
/// is a fault of ours.
///
/// # Errors
/// A 500 when the JSON of one is not the other's.
pub fn reread<T: serde::de::DeserializeOwned>(
    value: &impl Serialize,
) -> Result<T, crate::api_error::ApiError> {
    serde_json::to_value(value)
        .and_then(serde_json::from_value)
        .map_err(crate::api_error::ApiError::internal)
}

/// [`reread`] for what a client sent: a mismatch is a bad request.
///
/// # Errors
/// A 400 when the JSON of one is not the other's.
pub fn reread_input<T: serde::de::DeserializeOwned>(
    value: &impl Serialize,
) -> Result<T, crate::api_error::ApiError> {
    serde_json::to_value(value)
        .and_then(serde_json::from_value)
        .map_err(|err| crate::api_error::ApiError::bad_request(err.to_string()))
}

/// The gallery view the server-rendered page asks for, as a listing filter.
#[must_use]
pub fn gallery_filter(query: &query::gallery::GalleryQuery) -> outfits::Filter {
    use dfl_types::{guardian::Class as Stored, outfit::Class};

    outfits::Filter {
        sort: match query.sort {
            query::gallery::GallerySort::Recent => outfits::Sort::Recent,
            query::gallery::GallerySort::Popular => outfits::Sort::Popular,
        },
        class: query.class.map(|class| match class {
            Class::Titan => Stored::Titan,
            Class::Hunter => Stored::Hunter,
            Class::Warlock => Stored::Warlock,
        }),
        author: query.author,
        tag: query.tag.clone(),
        search: query.search.clone(),
    }
}

/// Where `GET` serves the preview image of the outfit with this `code`.
fn image_path(outfit: &outfits::Model) -> Option<String> {
    outfit
        .image_key
        .as_ref()
        .map(|_| format!("/api/outfits/{}/image", outfit.code))
}

impl OutfitSummary {
    /// `details` as [`outfits::Model::details`] gives them for the page;
    /// the outfit's look is taken out of it.
    #[must_use]
    pub fn new(outfit: outfits::Model, details: &mut outfits::Details) -> Self {
        Self {
            look: details.looks.remove(&outfit.id).unwrap_or_default(),
            saves: details.saves.get(&outfit.id).copied().unwrap_or(0),
            image: image_path(&outfit),
            author: outfit
                .owner_id
                .and_then(|id| details.authors.get(&id).cloned()),
            author_id: outfit.owner_id,
            code: outfit.code,
            name: outfit.name,
            class: outfit.class,
            body: outfit.body,
            views: outfit.views,
            wears: outfit.wears,
            created_at: outfit.created_at,
        }
    }
}

/// The outfit as the editor reads it during server rendering; `None` when
/// the stored payload does not match the editor's format.
#[must_use]
pub fn shared_outfit(outfit: outfits::Model) -> Option<dfl_types::outfit::SharedOutfit> {
    Some(dfl_types::outfit::SharedOutfit {
        image: image_path(&outfit),
        payload: serde_json::from_value(outfit.payload).ok()?,
        code: outfit.code,
        name: outfit.name,
    })
}

impl OutfitResponse {
    /// `saves` as [`outfits::Model::save_count`] gives it.
    #[must_use]
    pub fn new(outfit: outfits::Model, author: Option<String>, saves: i64) -> Self {
        Self {
            image: image_path(&outfit),
            author,
            author_id: outfit.owner_id,
            code: outfit.code,
            name: outfit.name,
            payload: outfit.payload,
            views: outfit.views,
            saves,
            wears: outfit.wears,
            listed: outfit.listed,
            created_at: outfit.created_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use wardrobe::outfits::Payload;

    #[test]
    fn editor_and_server_read_each_others_payloads() {
        let stored = json!({
            "v": 1,
            "class": "warlock",
            "body": "female",
            "slots": {
                "helmet": { "item": 1, "ornament": 2, "shader": 3 },
                "arms": { "game": "destiny1", "item": 6, "shader": 7 },
                "class_item": { "item": 4 },
            },
            "weapon": { "item": 5, "shader": 3 },
            "pose": { "b_head": [10.0, -5.5, 0.0], "b_r_forearm": [-30.0, 0.0, 12.0] },
            "animation": "wave",
        });
        let server: Payload = serde_json::from_value(stored.clone()).expect("server reads");
        let editor: dfl_types::outfit::Payload =
            serde_json::from_value(stored.clone()).expect("editor reads");
        assert_eq!(
            serde_json::to_value(&server).expect("server writes"),
            stored
        );
        assert_eq!(
            serde_json::to_value(&editor).expect("editor writes"),
            stored
        );
    }
}
