//! Which files of Bungie's CDN the viewer may ask for.

use std::fmt;

/// The CDN folders the site reads: gear files, geometry, textures, the
/// Destiny 1 animations holding the guardian skeleton, and the icons of
/// items and emblems.
const FOLDERS: [&str; 5] = [GEAR, GEOMETRY, TEXTURES, ANIMATIONS, ICONS];

/// Gear files: an item's dyes and the parts of its model.
pub const GEAR: &str = "common/destiny2_content/geometry/gear/";

/// Meshes.
pub const GEOMETRY: &str = "common/destiny2_content/geometry/platform/mobile/geometry/";

/// The texture folder: containers of PNG and JPEG images, served with
/// them as WebP.
pub const TEXTURES: &str = "common/destiny2_content/geometry/platform/mobile/textures/";

/// The Destiny 1 animations holding the guardian skeleton.
pub const ANIMATIONS: &str = "common/destiny_content/animations/";

/// Icons of items and emblems, one JPEG or PNG each, served as WebP.
pub const ICONS: &str = "common/destiny2_content/icons/";

/// A file of one of the viewer's CDN folders: anything else is refused,
/// so the cache is no open proxy to Bungie.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CdnPath {
    folder: &'static str,
    file: String,
}

impl CdnPath {
    /// Parses `path`, relative to the CDN origin.
    #[must_use]
    pub fn parse(path: &str) -> Option<Self> {
        let (folder, file) = FOLDERS
            .iter()
            .find_map(|folder| Some((*folder, path.strip_prefix(folder)?)))?;
        let plain = !file.is_empty()
            && !file.starts_with('.')
            && file
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'));
        plain.then(|| Self {
            folder,
            file: file.to_owned(),
        })
    }

    /// The folder of the file: one of the constants of this module.
    #[must_use]
    pub const fn folder(&self) -> &'static str {
        self.folder
    }

    /// The file name, inside [`folder`](Self::folder).
    #[must_use]
    pub fn file(&self) -> &str {
        &self.file
    }

    /// The path relative to the CDN origin, as storage keys use it: `/` on
    /// every platform, because the local store refuses the `\` that
    /// `Path::join` puts on Windows.
    #[must_use]
    pub fn key(&self) -> String {
        format!("{}{}", self.folder, self.file)
    }

    /// Media type of the file as the cache serves it.
    #[must_use]
    pub fn content_type(&self) -> &'static str {
        if self.folder == ICONS {
            return "image/webp";
        }
        match self.file.rsplit_once('.').map(|(_, ext)| ext) {
            Some("js") => "application/json",
            _ => "application/octet-stream",
        }
    }
}

impl fmt::Display for CdnPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.folder, self.file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_files_of_the_viewer_folders_only() {
        let texture = "common/destiny2_content/geometry/platform/mobile/textures/ab12_3.tgxm.bin";
        let parsed = CdnPath::parse(texture).expect("texture path");
        assert_eq!(parsed.content_type(), "application/octet-stream");
        let icon = CdnPath::parse("common/destiny2_content/icons/ab12.jpg").expect("icon path");
        assert_eq!(icon.content_type(), "image/webp");
        assert!(CdnPath::parse("common/destiny2_content/geometry/gear/x.js").is_some());
        assert!(
            CdnPath::parse("common/destiny_content/animations/destiny_player_skeleton.js")
                .is_some()
        );

        for refused in [
            "common/destiny2_content/geometry/gear/",
            "common/destiny2_content/geometry/gear/../../../Platform/User",
            "common/destiny2_content/geometry/gear/sub/x.js",
            "common/destiny2_content/geometry/gear/.hidden",
            "common/destiny2_content/sandbox/x.js",
            "Platform/Destiny2/Manifest/",
        ] {
            assert_eq!(CdnPath::parse(refused), None, "{refused}");
        }
    }
}
