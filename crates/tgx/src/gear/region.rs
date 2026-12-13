//! Region indexes the original draws.

use std::ops::RangeInclusive;

/// Region indexes outside `-1..=26` are skipped, like the original.
const DRAWN: RangeInclusive<i32> = -1..=26;

/// Whether the region `index` is drawn.
pub(super) fn is_drawn(index: i32) -> bool {
    DRAWN.contains(&index)
}

/// Whether the region keyed `key` (an index as text) is drawn.
pub(super) fn is_drawn_key(key: &str) -> bool {
    key.parse().is_ok_and(is_drawn)
}
