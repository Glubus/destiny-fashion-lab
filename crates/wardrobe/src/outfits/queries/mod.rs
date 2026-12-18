//! What the outfits table can do: its queries, paging, and the ledger of
//! views.

mod model_ext;
pub(crate) mod page;
mod view_ledger;

pub use model_ext::{Details, ModelExt};
pub use page::MAX_PAGE;
pub use view_ledger::ViewLedger;
