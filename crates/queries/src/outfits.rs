//! The `outfits` table: the outfits shared from the editor.

use entities::{
    accounts, outfit_tags,
    outfits::{ActiveModel, Column, Entity, Model},
};
use sea_orm::{
    ActiveModelTrait as _,
    ActiveValue::Set,
    ColumnTrait, ConnectionTrait, DbErr, EntityTrait, JoinType, PaginatorTrait, QueryFilter,
    QueryOrder, QuerySelect, RelationTrait, SqlErr,
    prelude::Json,
    sea_query::{Cond, Expr, ExprTrait, LikeExpr, Query},
};

use crate::{Page, page::paginate};

/// What the gallery shows: listed outfits, narrowed by every part that is
/// `Some`.
#[derive(Debug, Default, Clone, Copy)]
pub struct Gallery<'a> {
    /// Only this account's.
    pub author: Option<i64>,
    /// Only this class (`titan`, `hunter`, `warlock`).
    pub class: Option<&'a str>,
    /// Most viewed first, instead of the newest first.
    pub popular: bool,
    /// Only the outfits carrying this normalized tag.
    pub tag: Option<&'a str>,
    /// Only the outfits matching every word of this text, in their name,
    /// one of their tags or their creator's name (see [`matching`]).
    pub search: Option<&'a str>,
}

/// Longest search, in words: the rest is ignored.
const SEARCH_WORDS: usize = 6;

/// `column` contains `text`, whatever `%` and `_` it has: they are letters.
fn contains(column: impl ColumnTrait, text: &str) -> sea_orm::sea_query::Expr {
    let mut pattern = String::from("%");
    for letter in text.chars() {
        if matches!(letter, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(letter);
    }
    pattern.push('%');
    Expr::col(column.as_column_ref()).like(LikeExpr::new(pattern).escape('\\'))
}

/// The condition on outfits for the words of `search`: each must be in the
/// name, a tag or the creator's name. `#word` looks in tags only and
/// `@word` in creators' names only.
fn matching(search: &str) -> Cond {
    search
        .split_whitespace()
        .take(SEARCH_WORDS)
        .fold(Cond::all(), |all, word| {
            let (tags, creators, names, text) = if let Some(text) = word.strip_prefix('#') {
                (true, false, false, text)
            } else if let Some(text) = word.strip_prefix('@') {
                (false, true, false, text)
            } else {
                (true, true, true, word)
            };
            if text.is_empty() {
                return all;
            }
            let mut any = Cond::any();
            if names {
                any = any.add(contains(Column::Name, text));
            }
            if tags {
                any = any.add(
                    Column::Id.in_subquery(
                        Query::select()
                            .column(outfit_tags::Column::OutfitId)
                            .from(outfit_tags::Entity)
                            .and_where(contains(outfit_tags::Column::Tag, text))
                            .to_owned(),
                    ),
                );
            }
            if creators {
                any = any.add(
                    Column::OwnerId.in_subquery(
                        Query::select()
                            .column(accounts::Column::Id)
                            .from(accounts::Entity)
                            .and_where(contains(accounts::Column::DisplayName, text))
                            .to_owned(),
                    ),
                );
            }
            all.add(any)
        })
}

/// An outfit to insert; its id, counters and dates are the database's.
#[derive(Debug, Clone, Copy)]
pub struct NewOutfit<'a> {
    pub code: &'a str,
    pub name: &'a str,
    pub payload: &'a Json,
    pub owner_id: i64,
    pub listed: bool,
    pub class: &'a str,
    pub body: &'a str,
    pub image_key: Option<&'a str>,
}

/// The outfit with this share code, if there is one.
///
/// # Errors
/// Database errors.
pub async fn find_by_code(db: &impl ConnectionTrait, code: &str) -> Result<Option<Model>, DbErr> {
    Entity::find().filter(Column::Code.eq(code)).one(db).await
}

/// How many outfits `owner` made.
///
/// # Errors
/// Database errors.
pub async fn count_owned(db: &impl ConnectionTrait, owner: i64) -> Result<u64, DbErr> {
    Entity::find()
        .filter(Column::OwnerId.eq(owner))
        .count(db)
        .await
}

/// Adds one view to the outfit with this id.
///
/// # Errors
/// Database errors.
pub async fn add_view(db: &impl ConnectionTrait, id: i64) -> Result<(), DbErr> {
    Entity::update_many()
        .col_expr(Column::Views, Expr::col(Column::Views).add(1))
        .filter(Column::Id.eq(id))
        .exec(db)
        .await?;
    Ok(())
}

/// Adds one wear to the outfit with this share code; an unknown code
/// changes nothing.
///
/// # Errors
/// Database errors.
pub async fn add_wear(db: &impl ConnectionTrait, code: &str) -> Result<(), DbErr> {
    Entity::update_many()
        .col_expr(Column::Wears, Expr::col(Column::Wears).add(1))
        .filter(Column::Code.eq(code))
        .exec(db)
        .await?;
    Ok(())
}

/// Page `page` (from 1) of the gallery `gallery` asks for: the newest
/// first, or the most viewed first and then the newest.
///
/// # Errors
/// Database errors.
pub async fn gallery(
    db: &impl ConnectionTrait,
    gallery: &Gallery<'_>,
    page: u64,
    page_size: u64,
) -> Result<Page<Model>, DbErr> {
    let mut select = Entity::find().filter(Column::Listed.eq(true));
    if let Some(author) = gallery.author {
        select = select.filter(Column::OwnerId.eq(author));
    }
    if let Some(class) = gallery.class {
        select = select.filter(Column::Class.eq(class));
    }
    if let Some(tag) = gallery.tag {
        select = select
            .join(
                JoinType::InnerJoin,
                outfit_tags::Relation::Outfits.def().rev(),
            )
            .filter(outfit_tags::Column::Tag.eq(tag));
    }
    if let Some(search) = gallery.search {
        select = select.filter(matching(search));
    }
    if gallery.popular {
        select = select.order_by_desc(Column::Views);
    }
    let select = select
        .order_by_desc(Column::CreatedAt)
        .order_by_desc(Column::Id);
    paginate(db, select, page, page_size).await
}

/// Page `page` (from 1) of the outfits `owner` made, listed or not, the
/// newest first.
///
/// # Errors
/// Database errors.
pub async fn owned_by(
    db: &impl ConnectionTrait,
    owner: i64,
    page: u64,
    page_size: u64,
) -> Result<Page<Model>, DbErr> {
    let select = Entity::find()
        .filter(Column::OwnerId.eq(owner))
        .order_by_desc(Column::CreatedAt)
        .order_by_desc(Column::Id);
    paginate(db, select, page, page_size).await
}

/// The share codes of everything `owner` made, the newest first.
///
/// # Errors
/// Database errors.
pub async fn codes_owned(db: &impl ConnectionTrait, owner: i64) -> Result<Vec<String>, DbErr> {
    Entity::find()
        .select_only()
        .column(Column::Code)
        .filter(Column::OwnerId.eq(owner))
        .order_by_desc(Column::CreatedAt)
        .order_by_desc(Column::Id)
        .into_tuple()
        .all(db)
        .await
}

/// Inserts `outfit`. `None` when its share code is taken (the unique index
/// settles it), so the caller can draw another.
///
/// # Errors
/// Database errors other than the taken code.
pub async fn insert(
    db: &impl ConnectionTrait,
    outfit: &NewOutfit<'_>,
) -> Result<Option<Model>, DbErr> {
    let row = ActiveModel {
        code: Set(outfit.code.to_owned()),
        name: Set(outfit.name.to_owned()),
        payload: Set(outfit.payload.clone()),
        owner_id: Set(Some(outfit.owner_id)),
        listed: Set(outfit.listed),
        class: Set(outfit.class.to_owned()),
        body: Set(outfit.body.to_owned()),
        image_key: Set(outfit.image_key.map(str::to_owned)),
        ..Default::default()
    };
    match row.insert(db).await {
        Err(err) if matches!(err.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) => Ok(None),
        result => result.map(Some),
    }
}

/// Deletes the outfit with this id. Whoever saved it must be let go first
/// (see [`crate::saved_outfits::delete_of_outfit`]).
///
/// # Errors
/// Database errors.
pub async fn delete(db: &impl ConnectionTrait, id: i64) -> Result<(), DbErr> {
    Entity::delete_by_id(id).exec(db).await?;
    Ok(())
}
