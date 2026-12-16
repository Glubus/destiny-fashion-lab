//! What the POC prints: a few startup lines, and the rest only on request.
//!
//! `say!` is the default output — the set and its shader with the load,
//! triangles and batches, the weapon likewise, the adapter and the frame
//! rate. `detail!` is everything diagnostic: part provenance, the game
//! effect inventory, pose and studio timings, the weapon's mount, the
//! per-frame numbers. `--verbose` (or `RUST_LOG`, or an audit mode such as
//! `--debug-batches`) turns the detail on.

use std::sync::atomic::{AtomicBool, Ordering};

static VERBOSE: AtomicBool = AtomicBool::new(false);

/// Whether the diagnostic lines print.
pub fn verbose() -> bool {
    VERBOSE.load(Ordering::Relaxed)
}

/// Turns the diagnostic lines on (`on`) or off. `RUST_LOG` set to anything
/// but `off`/`warn`/`error` turns them on too, whether the flag came or not.
pub fn set_verbose(on: bool) {
    let from_env = std::env::var("RUST_LOG").is_ok_and(|value| {
        !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "off" | "warn" | "error"
        )
    });
    VERBOSE.store(on || from_env, Ordering::Relaxed);
}

/// A line the default run prints.
macro_rules! say {
    ($($arg:tt)*) => {
        eprintln!($($arg)*)
    };
}

/// A diagnostic line: only with `--verbose` or an audit mode.
macro_rules! detail {
    ($($arg:tt)*) => {
        if $crate::log::verbose() {
            eprintln!($($arg)*);
        }
    };
}

pub(crate) use {detail, say};
