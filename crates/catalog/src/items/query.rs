use std::collections::{BTreeSet, HashMap};

use loco_rs::{
    controller::views::pagination::PagerMeta,
    model::query::{PageResponse, PaginationQuery},
};
use sea_orm::{
    ColumnTrait, Condition, ConnectionTrait, DatabaseConnection, DerivePartialModel, EntityTrait,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect,
    sea_query::{Expr, LikeExpr},
};
use serde::Deserialize;

use super::{ActiveModel, Column, Entity, Kind, Model, Slot, look::asset_files, store::Entry};
use crate::Error;
use dfl_types::guardian::Class;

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
