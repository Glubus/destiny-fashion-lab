//! Which files of Bungie's CDN the viewer may ask for.

use std::fmt;

use crate::game::Game;

/// The CDN folders of one game's items, relative to the CDN origin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Folders {
    /// Gear files: an item's dyes and the parts of its model.
    pub gear: &'static str,
    /// Meshes.
    pub geometry: &'static str,
    /// Containers of PNG and JPEG images, served with them as WebP.
    pub textures: &'static str,
    /// Icons of items (and emblems), one JPEG or PNG each, served as WebP.
    pub icons: &'static str,
}

impl Folders {
    pub const DESTINY2: Self = Self {
        gear: "common/destiny2_content/geometry/gear/",
        geometry: "common/destiny2_content/geometry/platform/mobile/geometry/",
        textures: "common/destiny2_content/geometry/platform/mobile/textures/",
        icons: "common/destiny2_content/icons/",
    };
    pub const DESTINY1: Self = Self {
        gear: "common/destiny_content/geometry/gear/",
        geometry: "common/destiny_content/geometry/platform/mobile/geometry/",
        textures: "common/destiny_content/geometry/platform/mobile/textures/",
        icons: "common/destiny_content/icons/",
    };

    /// The folders of `game`'s items.
    #[must_use]
    pub const fn of(game: Game) -> Self {
        match game {
            Game::Destiny2 => Self::DESTINY2,
            Game::Destiny1 => Self::DESTINY1,
        }
    }

    /// Whether `folder` holds texture containers, of either game.
    #[must_use]
    pub fn is_textures(folder: &str) -> bool {
        folder == Self::DESTINY2.textures || folder == Self::DESTINY1.textures
    }

    /// Whether `folder` holds icons, of either game.
    #[must_use]
    pub fn is_icons(folder: &str) -> bool {
        folder == Self::DESTINY2.icons || folder == Self::DESTINY1.icons
    }
}

/// The Destiny 1 animations holding the guardian skeleton.
pub const ANIMATIONS: &str = "common/destiny_content/animations/";

/// The CDN folders the site reads: each game's gear files, geometry,
/// textures and icons, and the animations holding the guardian skeleton.
const ALLOWED: [&str; 9] = [
    Folders::DESTINY2.gear,
    Folders::DESTINY2.geometry,
    Folders::DESTINY2.textures,
    Folders::DESTINY2.icons,
    Folders::DESTINY1.gear,
    Folders::DESTINY1.geometry,
    Folders::DESTINY1.textures,
    Folders::DESTINY1.icons,
    ANIMATIONS,
];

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
        let (folder, file) = ALLOWED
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

    /// The folder of the file: one of [`Folders`] or [`ANIMATIONS`].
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
        if Folders::is_icons(self.folder) {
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
        let d1_icon = CdnPath::parse("common/destiny_content/icons/ab12.jpg").expect("D1 icon");
        assert_eq!(d1_icon.content_type(), "image/webp");
        assert!(CdnPath::parse("common/destiny_content/geometry/gear/x.js").is_some());

        for refused in [
            "common/destiny2_content/geometry/gear/",
            "common/destiny2_content/geometry/gear/../../../Platform/User",
            "common/destiny2_content/geometry/gear/sub/x.js",
            "common/destiny2_content/geometry/gear/.hidden",
            "common/destiny2_content/sandbox/x.js",
            "Platform/Destiny2/Manifest/",
            // Destiny 1 folders beside the four the viewer reads.
            "common/destiny_content/sqlite/en/world_sql_content_39adcbfdc2021172e8ccf4720ca76023.content",
            "common/destiny_content/sqlite/asset/asset_sql_content_6fe4d7d9b58c335d4d484ab081e3ef36.content",
            "common/destiny_content/geometry/platform/web/geometry/x.tgxm",
            "common/destiny_content/geometry/gear/sub/x.js",
            "common/destiny_content/x.js",
        ] {
            assert_eq!(CdnPath::parse(refused), None, "{refused}");
        }
    }
}
