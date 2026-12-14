use std::collections::{BTreeSet, HashMap};

use loco_rs::{
    controller::views::pagination::PagerMeta,
    model::query::{PageResponse, PaginationQuery},
};
use queries::items::Search;
use sea_orm::{ConnectionTrait, DatabaseConnection};
use serde::Deserialize;

use super::{ActiveModel, Kind, Model, Slot, look::asset_files, store::Entry};
use crate::Error;
use dfl_types::guardian::Class;

pub use queries::items::Summary;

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
        queries::items::find(db, hash)
            .await?
            .ok_or(Error::NotFound { hash })
    }

    async fn cdn_files(db: &DatabaseConnection) -> Result<Vec<String>, Error> {
        let rows = queries::items::assets_and_icons(db).await?;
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
        Ok(queries::items::summaries(db, hashes)
            .await?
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
        Ok(queries::items::find_many(db, hashes)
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
    ) -> Result<PageResponse<Summary>, Error> {
        let search = Search {
            only,
            kind: filter.kind.map(Kind::as_str),
            class: filter.class.map(Class::as_str),
            slot: filter.slot.map(Slot::as_str),
            name: filter.q.as_deref(),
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

    async fn replace_all<C>(db: &C, entries: Vec<Entry>) -> Result<(), Error>
    where
        C: ConnectionTrait,
    {
        let rows = entries.into_iter().map(ActiveModel::from).collect();
        Ok(queries::items::replace_all(db, rows).await?)
    }
}
