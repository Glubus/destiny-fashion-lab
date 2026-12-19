//! The `items` table: the catalog of gear.

use entities::items::{ActiveModel, Column, Entity, Model};
use sea_orm::{
    ColumnTrait, Condition, ConnectionTrait, DbErr, DerivePartialModel, EntityTrait,
    FromQueryResult, QueryFilter, QueryOrder, QuerySelect,
    prelude::Json,
    sea_query::{Expr, LikeExpr},
};

use crate::{Page, page::paginate, sql};

/// Rows per insert statement: 13 bound columns each stays far below
/// `SQLite`'s 32 766 variables.
const INSERT_BATCH: usize = 1000;

/// Longest name search, in characters: item names are shorter.
const SEARCH_MAX_CHARS: usize = 64;

/// See `sql/items/newest_of_its_look.sql`.
const NEWEST_OF_ITS_LOOK: &str = sql::body(include_str!("../sql/items/newest_of_its_look.sql"));

/// See `sql/items/with_any_dye.sql`.
const WITH_ANY_DYE: &str = sql::body(include_str!("../sql/items/with_any_dye.sql"));

/// See `sql/items/with_color.sql`.
const WITH_COLOR: &str = sql::body(include_str!("../sql/items/with_color.sql"));

/// A shader whose colors are not set yet, with what they are read from.
#[derive(Debug, Clone, FromQueryResult)]
pub struct UncoloredShader {
    pub game: String,
    pub hash: i64,
    pub icon: Option<String>,
    pub asset: Json,
    pub dye_slots: Json,
}

/// A catalog row without its asset, for lists.
#[derive(Debug, Clone, DerivePartialModel)]
#[sea_orm(entity = "Entity")]
pub struct Summary {
    pub game: String,
    pub hash: i64,
    pub name: String,
    pub icon: Option<String>,
    pub kind: String,
    pub class: Option<String>,
    pub slot: Option<String>,
    pub exotic: bool,
    pub source: Option<String>,
    /// Dye investment hash → armor dye channel.
    pub dye_slots: Json,
    /// A shader's dye tints, as JSON (see [`set_colors`]).
    pub palette: Option<String>,
    /// A shader's color families, a JSON array of names (see
    /// [`set_colors`]).
    pub colors: Option<String>,
}

/// What a catalog search asks for; every part that is `Some` narrows it.
#[derive(Debug, Default, Clone, Copy)]
pub struct Search<'a> {
    /// Only items of this game (`destiny2`, `destiny1`).
    pub game: Option<&'a str>,
    /// Only items with these hashes.
    pub only: Option<&'a [u32]>,
    pub kind: Option<&'a str>,
    /// This class, and what fits every class (no class).
    pub class: Option<&'a str>,
    pub slot: Option<&'a str>,
    /// Part of the name, case-insensitive; `%`, `_` and `\` mean themselves.
    /// Only its first 64 characters count, and a blank one asks nothing.
    pub name: Option<&'a str>,
    /// Only items with a dye among these (investment hashes): with the
    /// animated dyes, the items that have an effect in game. Empty: none.
    pub dyes: Option<&'a [u32]>,
    /// Only items in every one of these color families (see
    /// [`set_colors`]).
    pub colors: &'a [&'a str],
    /// Only exotic items (`true`), or only the others (`false`).
    pub exotic: Option<bool>,
}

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

fn hashes(hashes: &[u32]) -> impl Iterator<Item = i64> + '_ {
    hashes.iter().copied().map(i64::from)
}

/// The item of `game` with this hash, if the catalog has it.
///
/// # Errors
/// Database errors.
pub async fn find(
    db: &impl ConnectionTrait,
    game: &str,
    hash: u32,
) -> Result<Option<Model>, DbErr> {
    Entity::find()
        .filter(Column::Game.eq(game))
        .filter(Column::Hash.eq(i64::from(hash)))
        .one(db)
        .await
}

/// The items of `game` with these hashes, in no order; unknown hashes are
/// absent.
///
/// # Errors
/// Database errors.
pub async fn find_many(
    db: &impl ConnectionTrait,
    game: &str,
    wanted: &[u32],
) -> Result<Vec<Model>, DbErr> {
    Entity::find()
        .filter(Column::Game.eq(game))
        .filter(Column::Hash.is_in(hashes(wanted)))
        .all(db)
        .await
}

/// The same as [`find_many`] without the assets, for what only names and
/// shows an item.
///
/// # Errors
/// Database errors.
pub async fn summaries(
    db: &impl ConnectionTrait,
    game: &str,
    wanted: &[u32],
) -> Result<Vec<Summary>, DbErr> {
    Entity::find()
        .filter(Column::Game.eq(game))
        .filter(Column::Hash.is_in(hashes(wanted)))
        .into_partial_model::<Summary>()
        .all(db)
        .await
}

/// The game, the asset and the icon of every item, for the list of files
/// the catalog uses.
///
/// # Errors
/// Database errors.
pub async fn assets_and_icons(
    db: &impl ConnectionTrait,
) -> Result<Vec<(String, Json, Option<String>)>, DbErr> {
    Entity::find()
        .select_only()
        .column(Column::Game)
        .column(Column::Asset)
        .column(Column::Icon)
        .into_tuple()
        .all(db)
        .await
}

/// The hash, collectible hash and look key of every item of `game`, for
/// what an account owns to be matched against them.
///
/// # Errors
/// Database errors.
pub async fn looks(
    db: &impl ConnectionTrait,
    game: &str,
) -> Result<Vec<(i64, Option<i64>, String)>, DbErr> {
    Entity::find()
        .select_only()
        .column(Column::Hash)
        .column(Column::CollectibleHash)
        .column(Column::LookKey)
        .filter(Column::Game.eq(game))
        .into_tuple()
        .all(db)
        .await
}

/// Page `page` (from 1) of what `search` asks for: one item per look (see
/// `sql/items/newest_of_its_look.sql`), sorted by name, then hash.
///
/// # Errors
/// Database errors.
pub async fn search(
    db: &impl ConnectionTrait,
    search: &Search<'_>,
    page: u64,
    page_size: u64,
) -> Result<Page<Summary>, DbErr> {
    let mut select = Entity::find();
    if let Some(game) = search.game {
        select = select.filter(Column::Game.eq(game));
    }
    if let Some(only) = search.only {
        select = select.filter(Column::Hash.is_in(hashes(only)));
    }
    if let Some(kind) = search.kind {
        select = select.filter(Column::Kind.eq(kind));
    }
    if let Some(class) = search.class {
        select = select.filter(
            Condition::any()
                .add(Column::Class.eq(class))
                .add(Column::Class.is_null()),
        );
    }
    if let Some(slot) = search.slot {
        select = select.filter(Column::Slot.eq(slot));
    }
    for color in search.colors {
        select = select.filter(Expr::cust_with_values(WITH_COLOR, [*color]));
    }
    if let Some(exotic) = search.exotic {
        select = select.filter(Column::Exotic.eq(exotic));
    }
    if let Some(dyes) = search.dyes {
        let dyes = Json::from(dyes.to_vec());
        select = select.filter(Expr::cust_with_values(WITH_ANY_DYE, [dyes.to_string()]));
    }
    select = select.filter(Expr::cust(NEWEST_OF_ITS_LOOK));
    if let Some(name) = search.name.map(str::trim).filter(|name| !name.is_empty()) {
        select = select.filter(Column::Name.like(name_pattern(name)));
    }
    let select = select
        .order_by_asc(Column::Name)
        .order_by_asc(Column::Hash)
        .into_partial_model::<Summary>();
    paginate(db, select, page, page_size).await
}

/// The shaders whose colors are not set yet, with what they are read from.
///
/// # Errors
/// Database errors.
pub async fn shaders_without_colors(
    db: &impl ConnectionTrait,
) -> Result<Vec<UncoloredShader>, DbErr> {
    Entity::find()
        .select_only()
        .column(Column::Game)
        .column(Column::Hash)
        .column(Column::Icon)
        .column(Column::Asset)
        .column(Column::DyeSlots)
        .filter(Column::Kind.eq("shader"))
        .filter(Column::Colors.is_null())
        .order_by_asc(Column::Game)
        .order_by_asc(Column::Hash)
        .into_model::<UncoloredShader>()
        .all(db)
        .await
}

/// What [`set_colors`] stores for one item.
#[derive(Debug, Clone, Copy)]
pub struct Colors<'a> {
    pub game: &'a str,
    pub hash: u32,
    /// The family names, a JSON array.
    pub colors: &'a str,
    /// The dye tints, as JSON; `None` when the item has none.
    pub palette: Option<&'a str>,
}

/// Sets the color families and the palette of items, as the color filter of
/// [`search`] and the summaries read them.
///
/// # Errors
/// Database errors.
pub async fn set_colors(db: &impl ConnectionTrait, rows: &[Colors<'_>]) -> Result<(), DbErr> {
    for row in rows {
        Entity::update_many()
            .col_expr(Column::Colors, Expr::value(row.colors))
            .col_expr(Column::Palette, Expr::value(row.palette))
            .filter(Column::Game.eq(row.game))
            .filter(Column::Hash.eq(i64::from(row.hash)))
            .exec(db)
            .await?;
    }
    Ok(())
}

/// Replaces the catalog of `game` with `rows`, which should all be of that
/// game; the other game's items stay. Run it on a transaction to make the
/// swap atomic with whatever records it.
///
/// # Errors
/// Database errors.
pub async fn replace(
    db: &impl ConnectionTrait,
    game: &str,
    rows: Vec<ActiveModel>,
) -> Result<(), DbErr> {
    Entity::delete_many()
        .filter(Column::Game.eq(game))
        .exec(db)
        .await?;
    crate::insert_in_batches(db, rows, INSERT_BATCH).await
}
