//! Paging of the outfit lists.

use loco_rs::prelude::*;

/// Furthest gallery page a client may ask for: far past any real one, and
/// small enough that its offset cannot overflow.
pub const MAX_PAGE: u64 = 10_000;
/// Most outfits a list returns at once, whoever asks.
const LIST_MAX_PAGE_SIZE: u64 = 100;

/// `pagination` with its page within `1..=`[`MAX_PAGE`] and its size within
/// `1..=`[`LIST_MAX_PAGE_SIZE`]: a page far past the end is an empty one, and
/// the offset cannot overflow.
pub(super) fn bounded(pagination: &query::PaginationQuery) -> query::PaginationQuery {
    query::PaginationQuery {
        page: pagination.page.clamp(1, MAX_PAGE),
        page_size: pagination.page_size.clamp(1, LIST_MAX_PAGE_SIZE),
    }
}

/// `page` as loco's page response, with the page number `requested`.
pub(crate) fn response<T>(
    page: queries::Page<T>,
    requested: &query::PaginationQuery,
) -> query::PageResponse<T> {
    query::PageResponse {
        page: page.items,
        meta: PagerMeta {
            page: requested.page,
            page_size: page.page_size,
            total_pages: page.total_pages,
            total_items: page.total_items,
        },
    }
}
