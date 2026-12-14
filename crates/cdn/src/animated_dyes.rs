//! Which dyes the game animates (Photo Finish's color cycle, scrolling
//! details, pulsing glows), from the animated dyes' programs the site
//! serves to the viewer (`pkg/dye-animations.bin`, extracted from the game
//! and absent from the repository). Without that file, nothing is animated.

use std::{io::ErrorKind, path::Path};

use tgx::DyeAnimations;

/// Where the table sits under the site root.
pub const FILE: &str = "pkg/dye-animations.bin";

/// The animated dyes, by investment hash.
#[derive(Debug, Default)]
pub struct AnimatedDyes(DyeAnimations);

impl AnimatedDyes {
    /// The table at `path`; empty when there is none or it is unreadable.
    #[must_use]
    pub fn read(path: &Path) -> Self {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == ErrorKind::NotFound => return Self::default(),
            Err(err) => {
                tracing::warn!(%err, path = %path.display(), "reading the animated dyes");
                return Self::default();
            }
        };
        DyeAnimations::parse(&bytes).map_or_else(
            |err| {
                tracing::warn!(%err, path = %path.display(), "parsing the animated dyes");
                Self::default()
            },
            Self,
        )
    }

    /// The investment hashes of the animated dyes, sorted.
    #[must_use]
    pub fn hashes(&self) -> Vec<u32> {
        let mut hashes: Vec<u32> = self.0.hashes().collect();
        hashes.sort_unstable();
        hashes
    }

    /// Whether a dye of `dye_slots` (investment hash → channel, as the
    /// catalog stores it) is animated.
    #[must_use]
    pub fn any(&self, dye_slots: &serde_json::Value) -> bool {
        dye_slots.as_object().is_some_and(|slots| {
            slots
                .keys()
                .filter_map(|hash| hash.parse().ok())
                .any(|hash| self.0.get(hash).is_some())
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A table animating the dye of investment hash 42.
    fn table() -> Vec<u8> {
        let mut bytes = b"D2DA".to_vec();
        for word in [1_u32, 1, 42] {
            bytes.extend(word.to_le_bytes());
        }
        // Push constant 0, pop it into the primary emissive color.
        bytes.extend([4, 0, 1, 0, 0x42, 0x00, 0x52, 0x04]);
        bytes.extend([0_u8; 16]);
        bytes
    }

    #[test]
    fn an_item_is_animated_when_one_of_its_dyes_is() {
        let path =
            std::env::temp_dir().join(format!("dfl-animated-dyes-{}.bin", std::process::id()));
        std::fs::write(&path, table()).unwrap();
        let dyes = AnimatedDyes::read(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(dyes.any(&json!({ "7": 0, "42": 2 })));
        assert!(!dyes.any(&json!({ "7": 0 })));
        assert_eq!(dyes.hashes(), [42]);
        assert!(!AnimatedDyes::read(&path).any(&json!({ "42": 0 })));
    }
}
