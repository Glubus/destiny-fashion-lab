use sea_orm::{ConnectionTrait, DbErr, PaginatorTrait, SelectorTrait};

/// One page of a query, with the size of the whole result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T> {
    pub items: Vec<T>,
    /// The page size asked for, at least 1.
    pub page_size: u64,
    pub total_items: u64,
    pub total_pages: u64,
}

/// Page number `page` (from 1; 0 reads as 1) of `select`, `page_size` rows
/// to a page (0 reads as 1).
pub(crate) async fn paginate<'db, C, S>(
    db: &'db C,
    select: S,
    page: u64,
    page_size: u64,
) -> Result<Page<<<S as PaginatorTrait<'db, C>>::Selector as SelectorTrait>::Item>, DbErr>
where
    C: ConnectionTrait + Sync,
    S: PaginatorTrait<'db, C> + Send,
{
    let page_size = page_size.max(1);
    let paginator = select.paginate(db, page_size);
    let totals = paginator.num_items_and_pages().await?;
    Ok(Page {
        items: paginator.fetch_page(page.saturating_sub(1)).await?,
        page_size,
        total_items: totals.number_of_items,
        total_pages: totals.number_of_pages,
    })
}
