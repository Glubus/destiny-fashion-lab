//! One page of a query, as loco's `fetch_page` reads it, with the database's
//! own error kept.

use loco_rs::{
    controller::views::pagination::PagerMeta,
    model::query::{PageResponse, PaginationQuery},
};
use sea_orm::{ConnectionTrait, PaginatorTrait, SelectorTrait};

use crate::Error;

/// The page `pagination` asks for of `selector`; a page size of 0 reads as 1.
pub(crate) async fn fetch<'db, C, S>(
    db: &'db C,
    selector: S,
    pagination: &PaginationQuery,
) -> Result<PageResponse<<<S as PaginatorTrait<'db, C>>::Selector as SelectorTrait>::Item>, Error>
where
    C: ConnectionTrait + Sync,
    S: PaginatorTrait<'db, C> + Send,
{
    let page_size = pagination.page_size.max(1);
    let paginator = selector.paginate(db, page_size);
    let totals = paginator.num_items_and_pages().await?;
    let page = paginator
        .fetch_page(pagination.page.saturating_sub(1))
        .await?;
    Ok(PageResponse {
        page,
        meta: PagerMeta {
            page: pagination.page,
            page_size,
            total_pages: totals.number_of_pages,
            total_items: totals.number_of_items,
        },
    })
}
