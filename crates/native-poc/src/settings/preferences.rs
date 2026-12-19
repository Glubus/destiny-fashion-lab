//! The preferences file.

use std::path::Path;

/// The preferences the panel writes: `<data-dir>/settings.json`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Preferences {
    /// Fetch the catalog version when the app starts. On by default, as the
    /// app always did before the panel existed.
    #[serde(default = "yes")]
    pub auto_check: bool,
}

pub(super) fn yes() -> bool {
    true
}

impl Default for Preferences {
    fn default() -> Self {
        Self { auto_check: true }
    }
}

impl Preferences {
    /// The preferences at `dir`, or the defaults when the file is absent or
    /// does not read.
    #[must_use]
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join("settings.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Writes the preferences, creating `dir`.
    ///
    /// # Errors
    /// The directory or the file could not be written.
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join("settings.json"), serde_json::to_vec_pretty(self)?)
    }
}
