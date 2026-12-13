use loco_rs::model::query::PageResponse;

/// A page of results: the items, plus the framework's pagination metadata
/// flattened alongside them.
///
/// The field names are exactly `PagerMeta`'s (`page`, `page_size`,
/// `total_pages`, `total_items`), so an app has one pagination vocabulary
/// whether a handler answers with this typed envelope or with the framework's
/// own `Pager`. Build it with [`Page::from_query`] rather than by hand — that
/// is what keeps the two in step.
#[derive(serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct Page<T> {
    pub items: Vec<T>,
    /// The page number, from 1.
    pub page: u64,
    /// Entries per page, as clamped by the server.
    pub page_size: u64,
    pub total_pages: u64,
    /// Entries over all pages.
    pub total_items: u64,
}

impl<T> Page<T> {
    /// Build a page from a paginated query (`query::paginate`,
    /// `query::fetch_page`), mapping each model onto its DTO.
    pub fn from_query<M>(res: PageResponse<M>) -> Self
    where
        T: From<M>,
    {
        Self::map_query(res, T::from)
    }

    /// Like [`Self::from_query`], with `item` making each DTO.
    pub fn map_query<M>(res: PageResponse<M>, item: impl FnMut(M) -> T) -> Self {
        Self {
            items: res.page.into_iter().map(item).collect(),
            page: res.meta.page,
            page_size: res.meta.page_size,
            total_pages: res.meta.total_pages,
            total_items: res.meta.total_items,
        }
    }
}

/// What an error answers: the framework's error body, `error` being a short
/// machine-readable reason. Only the fields that apply are present.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct ErrorResponse {
    #[schema(example = "not_found")]
    pub error: Option<String>,
    #[schema(example = "Resource was not found")]
    pub description: Option<String>,
    /// Problems by field, on a `422`: `name`, a slot (`helmet`, `arms`, …),
    /// `weapon`, `pose`, `animation` or `image`.
    #[schema(example = json!({ "helmet": "item 1 is not an armor piece" }))]
    pub errors: Option<std::collections::BTreeMap<String, String>>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
    pub details: Option<serde_json::Value>,
}
