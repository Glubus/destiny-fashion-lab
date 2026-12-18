//! The cross-item rules the equipped set broadcasts.

use std::collections::HashSet;

use tgx::{
    CoopTable,
    PartKey,
};



/// The cross-item rules and the channels the equipped set broadcasts.
pub(crate) struct Coop<'a> {
    pub(crate) table: Option<&'a CoopTable>,
    pub(crate) broadcast: HashSet<u32>,
}

impl Coop<'_> {
    /// Whether every channel the part reads is broadcast: a part whose
    /// partner is not equipped is dropped (see [`tgx::CoopTable`]).
    pub(crate) fn draws(&self, pattern: u32, part: &tgx::Part) -> bool {
        let Some(table) = self.table else {
            return true;
        };
        let key = PartKey {
            pattern,
            start_index: part.start_index,
            index_count: part.index_count,
        };
        table
            .needs(&key)
            .iter()
            .all(|channel| self.broadcast.contains(channel))
    }
}
