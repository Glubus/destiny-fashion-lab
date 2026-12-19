//! Small formatters and counters the panel shares.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::catalog::Snapshot;

/// The entries a snapshot holds, for the counts.
#[must_use]
pub fn entry_count(snapshot: &Snapshot) -> usize {
    snapshot.shader_list.len()
        + snapshot
            .slots
            .iter()
            .map(|lists| lists.armor.len() + lists.ornaments.len())
            .sum::<usize>()
}

/// The current time as `HH:MM:SS` (UTC: the machine's clock has no zone
/// here).
#[must_use]
pub fn clock() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let day = secs % 86_400;
    format!(
        "{:02}:{:02}:{:02} UTC",
        day / 3600,
        day % 3600 / 60,
        day % 60
    )
}

/// A byte count as the panel writes it: `842 B`, `48.2 KiB`, `7.4 MiB`.
#[must_use]
pub fn bytes(count: u64) -> String {
    if count < 1024 {
        format!("{count} B")
    } else if count < 1024 * 1024 {
        format!("{:.1} KiB", count as f64 / 1024.0)
    } else {
        format!("{:.1} MiB", count as f64 / 1_048_576.0)
    }
}

/// What the settings panel's target line says: the build's target.
#[must_use]
pub fn target() -> String {
    format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
}
