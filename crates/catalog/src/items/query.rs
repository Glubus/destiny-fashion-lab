use std::collections::{BTreeSet, HashMap};

use loco_rs::{
    controller::views::pagination::PagerMeta,
    model::query::{PageResponse, PaginationQuery},
};
use queries::items::Search;
use sea_orm::{ConnectionTrait, DatabaseConnection};
use serde::Deserialize;

use super::{ActiveModel, Kind, Model, ShaderColors, Slot, look::asset_files, store::Entry};
use crate::Error;
use dfl_types::{
    catalog::ShaderColor,
    game::{Game, ItemId},
    guardian::Class,
    query::catalog::CatalogQuery,
};

pub use queries::items::Summary;

/// Catalog list filters. `class` also matches class-agnostic objects
/// (shaders, shared ornaments), which fit every class.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::IntoParams))]
#[cfg_attr(feature = "openapi", into_params(parameter_in = Query))]
pub struct Filter {
    /// Only this game's entries: `destiny2` (the default) or `destiny1`.
    pub game: Option<Game>,
    /// Only this kind of entry.
    pub kind: Option<Kind>,
    /// Only this class, plus what fits every class (shaders, shared ornaments).
    pub class: Option<Class>,
    /// Only this armor slot.
    pub slot: Option<Slot>,
    /// Part of the name.
    pub q: Option<String>,
    /// `true`: only what the signed-in account owns, looks included (needs
    /// the session cookie). Bungie tells it for Destiny 2 only: a Destiny 1
    /// search finds nothing owned.
    pub owned: Option<bool>,
    /// `true`: only shaders with an effect in game, that is one of their
    /// dyes is animated. Ignored unless `kind=shader`.
    pub effect: Option<bool>,
    /// Only shaders that have every one of these color families, a comma
    /// separated list (`red,black`) of at most two: more are ignored. The
    /// families are those of a shader's dyes and of its icon. Ignored unless
    /// `kind=shader`; a shader the import has not colored yet is in none.
    #[serde(default, deserialize_with = "color_list")]
    #[cfg_attr(
        feature = "openapi",
        param(value_type = Option<String>, example = "red,black")
    )]
    pub colors: Vec<ShaderColor>,
    /// `true`: only exotic entries; `false`: only the others.
    pub exotic: Option<bool>,
}

/// Reads `red,black` as color families; an unknown name is an error.
fn color_list<'de, D>(deserializer: D) -> Result<Vec<ShaderColor>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let list = String::deserialize(deserializer)?;
    list.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| {
            ShaderColor::from_name(name)
                .ok_or_else(|| serde::de::Error::custom(format!("unknown color `{name}`")))
        })
        .collect()
}

/// A shader whose colors are not known yet, with what they are read from.
#[derive(Debug, Clone, PartialEq)]
pub struct UncoloredShader {
    pub game: Game,
    pub hash: u32,
    /// CDN path of its icon; `None` when it has none.
    pub icon: Option<String>,
    /// Name of its gear file (the first of its asset's `gear`), which holds
    /// its dyes; `None` when it has none.
    pub gear: Option<String>,
    /// Dye investment hash → armor dye channel.
    pub dye_slots: serde_json::Value,
}

/// What the items table can do beyond what sea-orm gives [`Model`]. A trait,
/// because the entity lives in the `entities` crate and an inherent `impl` of
/// it cannot.
#[allow(async_fn_in_trait)]
pub trait ModelExt: Sized {
    /// # Errors
    /// [`Error::NotFound`] when no item of `game` has this hash.
    async fn find_by_hash(db: &DatabaseConnection, game: Game, hash: u32) -> Result<Self, Error>;

    /// The game of the item.
    #[must_use]
    fn game(&self) -> Game;

    /// Paths on Bungie's CDN of every file the catalog's items use (gear
    /// files, meshes, texture containers, icons), each once, sorted.
    ///
    /// # Errors
    /// Database errors.
    async fn cdn_files(db: &DatabaseConnection) -> Result<Vec<String>, Error>;

    /// The items of these ids without their assets, for what only names
    /// and shows an item; unknown ids are absent.
    ///
    /// # Errors
    /// Database errors.
    async fn find_summaries(
        db: &DatabaseConnection,
        ids: &[ItemId],
    ) -> Result<HashMap<ItemId, Summary>, Error>;

    /// Why this entry cannot be the ornament of `piece` (an armor piece),
    /// `None` when it can. An ornament fits its slot and class (or is
    /// shared), and an exotic ornament needs an exotic piece. A legendary
    /// armor piece of the same class and slot fits a legendary piece too:
    /// the game's transmog, where the armor itself is the ornament plug.
    #[must_use]
    fn ornament_misfit(&self, piece: &Self) -> Option<String>;

    /// Items of `game` with these hashes, keyed by hash; unknown hashes are
    /// absent.
    ///
    /// # Errors
    /// Database errors.
    async fn find_by_hashes(
        db: &DatabaseConnection,
        game: Game,
        hashes: &[u32],
    ) -> Result<HashMap<u32, Self>, Error>;

    /// One page of the catalog of `filter.game`, sorted by name; `only`
    /// restricts it to these hashes. `animated_dyes` are the investment
    /// hashes of the dyes the game animates, which `filter.effect` keeps
    /// the shaders of.
    ///
    /// # Errors
    /// Database errors.
    async fn search(
        db: &DatabaseConnection,
        filter: &Filter,
        pagination: &PaginationQuery,
        only: Option<&[u32]>,
        animated_dyes: &[u32],
    ) -> Result<PageResponse<Summary>, Error>;

    /// The shaders whose colors are not set yet, each with what they are
    /// read from.
    ///
    /// # Errors
    /// Database errors.
    async fn shaders_without_colors(db: &DatabaseConnection)
    -> Result<Vec<UncoloredShader>, Error>;

    /// Sets the color families and the palette of the shaders of these
    /// games and hashes.
    ///
    /// # Errors
    /// Database errors.
    async fn set_colors(
        db: &DatabaseConnection,
        colors: &[(Game, u32, ShaderColors)],
    ) -> Result<(), Error>;

    /// Replaces the catalog of `game` with `entries`, which are all of that
    /// game; the other game's items stay. Runs on the caller's transaction
    /// so the swap is atomic with the import record.
    ///
    /// # Errors
    /// Database errors.
    async fn replace<C>(db: &C, game: Game, entries: Vec<Entry>) -> Result<(), Error>
    where
        C: ConnectionTrait;
}

impl ModelExt for Model {
    async fn find_by_hash(db: &DatabaseConnection, game: Game, hash: u32) -> Result<Self, Error> {
        queries::items::find(db, game.as_str(), hash)
            .await?
            .ok_or(Error::NotFound { hash })
    }

    fn game(&self) -> Game {
        Game::parse(&self.game).unwrap_or_default()
    }

    async fn cdn_files(db: &DatabaseConnection) -> Result<Vec<String>, Error> {
        let rows = queries::items::assets_and_icons(db).await?;
        let mut files = BTreeSet::new();
        for (game, asset, icon) in &rows {
            let game = Game::parse(game).unwrap_or_default();
            files.extend(asset_files(asset, game));
            if let Some(icon) = icon {
                files.insert(icon.trim_start_matches('/').to_owned());
            }
        }
        Ok(files.into_iter().collect())
    }

    async fn find_summaries(
        db: &DatabaseConnection,
        ids: &[ItemId],
    ) -> Result<HashMap<ItemId, Summary>, Error> {
        let mut found = HashMap::with_capacity(ids.len());
        for game in Game::ALL {
            let hashes: Vec<u32> = ids
                .iter()
                .filter(|id| id.game == game)
                .map(|id| id.hash)
                .collect();
            if hashes.is_empty() {
                continue;
            }
            found.extend(
                queries::items::summaries(db, game.as_str(), &hashes)
                    .await?
                    .into_iter()
                    .filter_map(|item| {
                        Some((ItemId::new(game, u32::try_from(item.hash).ok()?), item))
                    }),
            );
        }
        Ok(found)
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
        game: Game,
        hashes: &[u32],
    ) -> Result<HashMap<u32, Self>, Error> {
        Ok(queries::items::find_many(db, game.as_str(), hashes)
            .await?
            .into_iter()
            .filter_map(|item| Some((u32::try_from(item.hash).ok()?, item)))
            .collect())
    }

    async fn search(
        db: &DatabaseConnection,
        filter: &Filter,
        pagination: &PaginationQuery,
        only: Option<&[u32]>,
        animated_dyes: &[u32],
    ) -> Result<PageResponse<Summary>, Error> {
        // Only shaders have colors and a dye effect to filter on.
        let shaders = filter.kind == Some(Kind::Shader);
        let colors: Vec<&str> = if shaders {
            filter
                .colors
                .iter()
                .take(CatalogQuery::MAX_COLORS)
                .map(|color| color.as_str())
                .collect()
        } else {
            Vec::new()
        };
        let search = Search {
            game: Some(filter.game.unwrap_or_default().as_str()),
            only,
            kind: filter.kind.map(Kind::as_str),
            class: filter.class.map(Class::as_str),
            slot: filter.slot.map(Slot::as_str),
            name: filter.q.as_deref(),
            dyes: (shaders && filter.effect == Some(true)).then_some(animated_dyes),
            colors: &colors,
            exotic: filter.exotic,
        };
        let page =
            queries::items::search(db, &search, pagination.page, pagination.page_size).await?;
        Ok(PageResponse {
            page: page.items,
            meta: PagerMeta {
                page: pagination.page,
                page_size: page.page_size,
                total_pages: page.total_pages,
                total_items: page.total_items,
            },
        })
    }

    async fn shaders_without_colors(
        db: &DatabaseConnection,
    ) -> Result<Vec<UncoloredShader>, Error> {
        Ok(queries::items::shaders_without_colors(db)
            .await?
            .into_iter()
            .filter_map(|shader| {
                let gear = shader.asset["gear"][0].as_str().map(str::to_owned);
                Some(UncoloredShader {
                    game: Game::parse(&shader.game)?,
                    hash: u32::try_from(shader.hash).ok()?,
                    icon: shader
                        .icon
                        .map(|icon| icon.trim_start_matches('/').to_owned()),
                    gear,
                    dye_slots: shader.dye_slots,
                })
            })
            .collect())
    }

    async fn set_colors(
        db: &DatabaseConnection,
        colors: &[(Game, u32, ShaderColors)],
    ) -> Result<(), Error> {
        let mut encoded = Vec::with_capacity(colors.len());
        for (game, hash, shader) in colors {
            let names: Vec<&str> = shader.colors.iter().map(|color| color.as_str()).collect();
            let palette = shader.palette.as_ref().map(serde_json::to_string);
            encoded.push((
                *game,
                *hash,
                serde_json::to_string(&names)?,
                palette.transpose()?,
            ));
        }
        let rows: Vec<_> = encoded
            .iter()
            .map(|(game, hash, colors, palette)| queries::items::Colors {
                game: game.as_str(),
                hash: *hash,
                colors,
                palette: palette.as_deref(),
            })
            .collect();
        Ok(queries::items::set_colors(db, &rows).await?)
    }

    async fn replace<C>(db: &C, game: Game, entries: Vec<Entry>) -> Result<(), Error>
    where
        C: ConnectionTrait,
    {
        let rows = entries.into_iter().map(ActiveModel::from).collect();
        Ok(queries::items::replace(db, game.as_str(), rows).await?)
    }
}
