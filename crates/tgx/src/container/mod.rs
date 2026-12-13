//! TGXM containers: a header, an entry table, then named files.

mod entry;
mod header;
mod tgxm;

pub use self::{entry::File, tgxm::Container};
