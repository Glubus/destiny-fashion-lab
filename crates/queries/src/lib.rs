//! Every database query of the workspace, one module per table.
//!
//! The domain crates (`catalog`, `wardrobe`, `accounts`, `wear`) keep their
//! rules and call the named functions here; no SQL and no sea-orm query
//! chain is written anywhere else. That holds by construction: the helpers a
//! query is built from (filters, joins, pagination) are private to this
//! crate, so all a caller can do is call a query by its name.
//!
//! The sea-orm builder writes the queries it states clearly. A query it
//! would obscure is SQL in `sql/<table>/<query>.sql`, formatted, with its
//! parameters documented at the top, and loaded with `include_str!` (see
//! [`sql`]).
//!
//! A query takes plain values (`u32` hashes, `&str` kinds) and returns rows
//! as the `entities` types, or a [`Page`] of them. Its errors are
//! [`sea_orm::DbErr`].

mod page;
mod sql;

pub mod accounts;
pub mod items;
pub mod manifest_definitions;
pub mod manifest_imports;
pub mod outfit_comments;
pub mod outfit_likes;
pub mod outfit_tags;
pub mod outfit_wear_counts;
pub mod outfits;
pub mod saved_outfits;
pub mod sessions;

pub use page::Page;

use sea_orm::{ActiveModelTrait, ConnectionTrait, DbErr, EntityTrait};

/// Inserts `rows` `batch` to a statement: one statement for all of them
/// could pass the database's limit of bound variables.
async fn insert_in_batches<A, C>(db: &C, rows: Vec<A>, batch: usize) -> Result<(), DbErr>
where
    A: ActiveModelTrait + Send,
    C: ConnectionTrait,
{
    let mut rows = rows.into_iter().peekable();
    while rows.peek().is_some() {
        let chunk: Vec<A> = rows.by_ref().take(batch).collect();
        <A::Entity as EntityTrait>::insert_many(chunk)
            .exec_without_returning(db)
            .await?;
    }
    Ok(())
}
