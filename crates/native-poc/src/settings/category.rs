//! The kinds of file in the store, and how a file or a URL is sorted.

/// One kind of file in the store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    Catalog,
    Icons,
    Gear,
    Meshes,
    Textures,
    Bundles,
    Rig,
    Other,
}

impl Category {
    pub const ALL: [Self; 8] = [
        Self::Catalog,
        Self::Icons,
        Self::Gear,
        Self::Meshes,
        Self::Textures,
        Self::Bundles,
        Self::Rig,
        Self::Other,
    ];

    /// What the panel calls it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Catalog => "Catalog",
            Self::Icons => "Icons",
            Self::Gear => "Gear",
            Self::Meshes => "Meshes",
            Self::Textures => "Textures",
            Self::Bundles => "Bundles",
            Self::Rig => "Skeleton & clips",
            Self::Other => "Other",
        }
    }

    /// The category of a file the index predates (its URL is lost): the
    /// extension says the icons and the clips, and a bundle's own first
    /// bytes say whether it leads with a gear file, a texture container or
    /// the item's JSON. A bundle holding gear, mesh and textures is
    /// `Bundles`.
    #[must_use]
    pub fn infer(path: &std::path::Path) -> Self {
        use std::io::Read as _;
        let ext = path
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or_default();
        match ext {
            "jpg" | "jpeg" | "png" | "webp" => return Self::Icons,
            "js" => return Self::Rig,
            "tgxm" => return Self::Meshes,
            _ => {}
        }
        let Ok(mut file) = std::fs::File::open(path) else {
            return Self::Other;
        };
        let mut head = [0u8; 16];
        let read = file.read(&mut head).unwrap_or(0);
        if read == 0 {
            return Self::Other;
        }
        if head[0] == b'{' {
            return Self::Catalog;
        }
        if ext == "bin" && read >= 8 {
            let length = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
            let body = &head[4..];
            let leads_gear = (length as u64) < path.metadata().map_or(0, |meta| meta.len())
                && (body[0] == b'{' || body[0] == 0xEF || body.starts_with(b"\r\n"));
            if leads_gear {
                return Self::Gear;
            }
            if body.starts_with(b"TGXM") {
                return Self::Textures;
            }
            return Self::Bundles;
        }
        Self::Other
    }

    /// The category of a URL the store wrote; the catalog's own JSON, the
    /// `/cdn` bundles and the animations are told apart by their paths.
    #[must_use]
    pub fn of(url: Option<&str>) -> Self {
        let Some(url) = url else {
            return Self::Other;
        };
        if url.contains("/api/") {
            return Self::Catalog;
        }
        if url.contains("/geometry/gear/") {
            return Self::Gear;
        }
        if url.contains("/platform/mobile/geometry/") {
            return Self::Meshes;
        }
        if url.contains("/platform/mobile/textures/") {
            return Self::Textures;
        }
        if url.contains("/icons/") || url.contains("/img/") {
            return Self::Icons;
        }
        if url.contains("/animations/") {
            return Self::Rig;
        }
        Self::Other
    }
}
