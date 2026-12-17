//! What the server does for a request, whichever door it came through: the
//! REST controllers and the server functions (`crate::rpc`) both call these.
//! A service takes the app context, who is asking and the input, and answers
//! with a value or an [`ApiError`](crate::api_error::ApiError); it knows
//! nothing of HTTP bodies or headers.

pub mod account;
mod caller;
pub mod catalog;
pub mod dim;
pub mod limits;
pub mod outfits;
pub mod saved;
pub mod session;
pub mod social;
pub mod wear;

pub use caller::Caller;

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
