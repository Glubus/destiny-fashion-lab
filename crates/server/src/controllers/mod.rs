pub mod auth;
pub mod catalog;
pub mod cdn;
pub mod docs;
pub mod me;
pub mod outfits;
pub mod public;
pub mod saved;

use loco_rs::model::query::PaginationQuery;

/// Highest page a listing serves: past it, the offset (page × page size)
/// could overflow.
const MAX_PAGE: u64 = 10_000;

/// `pagination` within bounds: 1 to `max_size` entries a page, pages 1 to
/// [`MAX_PAGE`].
pub(crate) fn bounded(mut pagination: PaginationQuery, max_size: u64) -> PaginationQuery {
    pagination.page_size = pagination.page_size.clamp(1, max_size);
    pagination.page = pagination.page.clamp(1, MAX_PAGE);
    pagination
}
