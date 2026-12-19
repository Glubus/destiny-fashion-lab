//! Downloads item files from Bungie's CDN.

use futures_util::future::{try_join, try_join_all};
use tgx::{Body, Files, Game};

#[cfg(target_arch = "wasm32")]
use super::parse::{Parsed, encoded_files};
use super::{CatalogItem, LoadedItem};
use crate::Error;

/// The CDN folders of an item's files.
#[derive(Debug, Clone, Copy)]
struct Folders {
    gear: &'static str,
    geometry: &'static str,
    textures: &'static str,
}

impl Folders {
    const DESTINY2: Self = Self {
        gear: "/common/destiny2_content/geometry/gear/",
        geometry: "/common/destiny2_content/geometry/platform/mobile/geometry/",
        textures: "/common/destiny2_content/geometry/platform/mobile/textures/",
    };
    /// Not in the server's copy of the CDN: Destiny 1 items load from
    /// Bungie's (`Cdn::new`).
    const DESTINY1: Self = Self {
        gear: "/common/destiny_content/geometry/gear/",
        geometry: "/common/destiny_content/geometry/platform/mobile/geometry/",
        textures: "/common/destiny_content/geometry/platform/mobile/textures/",
    };

    const fn of(item: &CatalogItem) -> Self {
        match item.game {
            Game::Destiny2 => Self::DESTINY2,
            Game::Destiny1 => Self::DESTINY1,
        }
    }
}

/// The guardian skeleton lives on the Destiny 1 side of the CDN.
const ANIMATION_PATH: &str = "/common/destiny_content/animations/";
const SKELETON_FILE: &str = "destiny_player_skeleton.js";
/// An animation `name` is the file `destiny_player_animation_<name>.js`.
const ANIMATION_FILE_PREFIX: &str = "destiny_player_animation_";

/// `file` of the CDN folder `folder`, as a bundle names it.
fn bundle_path(folder: &str, file: &str) -> String {
    format!("{}{file}", folder.trim_start_matches('/'))
}

/// An item's files as the server's bundles group them: the item's own
/// (gear, geometry, textures) in one, the dye textures most armor shares,
/// sorted, in another: the same request for every piece, which the browser
/// caches once.
fn bundle_groups(
    item: &CatalogItem,
    files: &Files<'_>,
    gear_file: &str,
) -> (Vec<String>, Vec<String>) {
    let folders = Folders::of(item);
    let mut dyes = item.asset.dye_textures();
    dyes.sort_unstable();
    let own = std::iter::once(bundle_path(folders.gear, gear_file))
        .chain(
            files
                .geometry
                .iter()
                .map(|f| bundle_path(folders.geometry, f)),
        )
        .chain(
            files
                .textures
                .iter()
                .filter(|f| dyes.binary_search(f).is_err())
                .map(|f| bundle_path(folders.textures, f)),
        )
        .collect();
    let dyes = dyes
        .iter()
        .map(|f| bundle_path(folders.textures, f))
        .collect();
    (own, dyes)
}

/// Where a native host keeps downloads: one file per URL, read before the
/// network and written after it. The browser's counterpart is the Cache API
/// (`cache.rs`), which the web keeps using; a `Cdn` without a store is the
/// web's.
pub trait DownloadStore: std::fmt::Debug + Send + Sync {
    /// The bytes already on disk for `url`.
    fn read(&self, url: &str) -> Option<Vec<u8>>;
    /// Keeps `bytes` for `url`, atomically.
    fn write(&self, url: &str, bytes: &[u8]);
    /// Whether `url` is already kept, without reading its bytes.
    fn contains(&self, url: &str) -> bool {
        self.read(url).is_some()
    }
    /// A miss is an error: the shell was asked to stay off the network.
    fn offline(&self) -> bool {
        false
    }
}

/// What downloading an item's files did: the requests it makes, how many of
/// them the store already answered, and the bytes read from the network.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Prefetch {
    /// URLs the item's files come from.
    pub files: usize,
    /// URLs fetched from the network.
    pub downloaded: usize,
    /// URLs the store already had.
    pub skipped: usize,
    /// Bytes fetched (not what the store already held).
    pub bytes: usize,
}

/// Downloads item files from Bungie's CDN.
#[derive(Debug, Clone)]
pub struct Cdn {
    client: reqwest::Client,
    base_url: String,
    /// Whether the origin is the server's copy, which bundles files.
    bundles: bool,
    /// The native shell's disk store; the web has none.
    store: Option<std::sync::Arc<dyn DownloadStore>>,
}

impl Cdn {
    /// `base_url` is the CDN origin, e.g. `https://www.bungie.net`.
    #[must_use]
    pub fn new(base_url: &str) -> Self {
        Self {
            client: reqwest::Client::new(),
            base_url: base_url.trim_end_matches('/').to_owned(),
            bundles: false,
            store: None,
        }
    }

    /// The server's copy of the CDN (`https://…/cdn`), which also sends an
    /// item's files in one response: one request per item instead of
    /// dozens, whose overhead dominates otherwise.
    #[must_use]
    pub fn server(base_url: &str) -> Self {
        Self {
            bundles: true,
            ..Self::new(base_url)
        }
    }

    /// Reads and writes every download through `store`: a file fetched once
    /// is served from disk next time, and with the store offline a miss
    /// fails instead of reaching the network.
    #[must_use]
    pub fn with_store(mut self, store: std::sync::Arc<dyn DownloadStore>) -> Self {
        self.store = Some(store);
        self
    }

    /// Downloads a CDN file.
    async fn get(&self, path: &str, file: &str) -> Result<Vec<u8>, Error> {
        self.get_url(format!("{}{path}{file}", self.base_url)).await
    }

    /// The URL of the bundle of `paths`, relative to the origin.
    fn bundle_url(&self, paths: &[String]) -> String {
        format!("{}/bundle?files={}", self.base_url, paths.join(","))
    }

    /// Downloads the files at `paths` (relative to the origin) in one
    /// bundle: each file is its length (`u32`, little-endian), then its
    /// bytes, in the order asked.
    async fn get_bundle(&self, paths: &[String]) -> Result<Vec<Vec<u8>>, Error> {
        let url = self.bundle_url(paths);
        let bundle = self.get_url(url.clone()).await?;
        let malformed = || Error::Bundle(url.clone());
        let mut files = Vec::with_capacity(paths.len());
        let mut rest = bundle.as_slice();
        while let Some((length, after)) = rest.split_first_chunk::<4>() {
            let length = usize::try_from(u32::from_le_bytes(*length)).map_err(|_| malformed())?;
            let (file, after) = after.split_at_checked(length).ok_or_else(malformed)?;
            files.push(file.to_vec());
            rest = after;
        }
        if rest.is_empty() && files.len() == paths.len() {
            Ok(files)
        } else {
            Err(malformed())
        }
    }

    /// Downloads `url`. In the browser, downloads are kept in the Cache
    /// API: CDN names are content hashes, so a cached copy never goes
    /// stale.
    async fn get_url(&self, url: String) -> Result<Vec<u8>, Error> {
        #[cfg(target_arch = "wasm32")]
        if let Some(bytes) = crate::web::cache::get(&url).await {
            return Ok(bytes);
        }
        if let Some(store) = &self.store {
            if let Some(bytes) = store.read(&url) {
                return Ok(bytes);
            }
            if store.offline() {
                return Err(Error::Offline(url));
            }
        }
        let response = self
            .client
            .get(&url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| Error::Http(url.clone(), e))?;
        let bytes: Vec<u8> = response
            .bytes()
            .await
            .map_err(|e| Error::Http(url.clone(), e))?
            .into();
        #[cfg(target_arch = "wasm32")]
        crate::web::cache::put(&url, &bytes);
        if let Some(store) = &self.store {
            store.write(&url, &bytes);
        }
        Ok(bytes)
    }

    /// Fetches an item's files into the store without decoding them: what
    /// "download all" needs, at no CPU beyond the transfer.
    ///
    /// # Errors
    /// [`Error::NoMobileContent`] or [`Error::NoGear`] for unusable assets,
    /// a download failure.
    pub async fn prefetch(&self, item: &CatalogItem, body: Body) -> Result<Prefetch, Error> {
        let files = item.asset.files(body).ok_or(Error::NoMobileContent)?;
        let gear_file = item.asset.gear.first().ok_or(Error::NoGear)?;
        let mut prefetch = Prefetch::default();
        if self.bundles {
            let (own, dyes) = bundle_groups(item, &files, gear_file);
            for paths in [own, dyes] {
                if paths.is_empty() {
                    continue;
                }
                prefetch.files += 1;
                let url = self.bundle_url(&paths);
                if self.held(&url) {
                    prefetch.skipped += 1;
                    continue;
                }
                let bytes = self.get_url(url).await?;
                prefetch.downloaded += 1;
                prefetch.bytes += bytes.len();
            }
            return Ok(prefetch);
        }
        let folders = Folders::of(item);
        let own: Vec<String> = std::iter::once(bundle_path(folders.gear, gear_file))
            .chain(
                files
                    .geometry
                    .iter()
                    .map(|f| bundle_path(folders.geometry, f)),
            )
            .chain(
                files
                    .textures
                    .iter()
                    .map(|f| bundle_path(folders.textures, f)),
            )
            .collect();
        for path in own {
            prefetch.files += 1;
            let url = format!("{}{path}", self.base_url);
            if self.held(&url) {
                prefetch.skipped += 1;
                continue;
            }
            prefetch.bytes += self.get_url(url).await?.len();
            prefetch.downloaded += 1;
        }
        Ok(prefetch)
    }

    /// Whether `url` is already in the store (or, without one, the browser
    /// cache knows nothing of it).
    fn held(&self, url: &str) -> bool {
        self.store.as_ref().is_some_and(|store| store.contains(url))
    }

    /// Downloads the guardian skeleton, which poses armor.
    ///
    /// # Errors
    /// A download failure or an invalid skeleton.
    pub async fn skeleton(&self) -> Result<tgx::Skeleton, Error> {
        let bytes = self.get(ANIMATION_PATH, SKELETON_FILE).await?;
        Ok(tgx::Skeleton::from_json(&bytes)?)
    }

    /// Downloads the animation `name` (`emote_clap`, …) of the guardian,
    /// made for `skeleton`.
    ///
    /// # Errors
    /// A download failure or an animation that does not fit the skeleton.
    pub async fn animation(
        &self,
        name: &str,
        skeleton: &tgx::Skeleton,
    ) -> Result<tgx::Clip, Error> {
        let bytes = self
            .get(ANIMATION_PATH, &format!("{ANIMATION_FILE_PREFIX}{name}.js"))
            .await?;
        Ok(tgx::Clip::from_json(&bytes, skeleton)?)
    }

    /// Downloads and decodes an item for `body`.
    ///
    /// # Errors
    /// [`Error::NoMobileContent`] or [`Error::NoGear`] for unusable assets,
    /// a download failure, or a decoding error.
    pub async fn load(&self, item: &CatalogItem, body: Body) -> Result<LoadedItem, Error> {
        let files = item.asset.files(body).ok_or(Error::NoMobileContent)?;
        let gear_file = item.asset.gear.first().ok_or(Error::NoGear)?;
        #[cfg(target_arch = "wasm32")]
        crate::web::decoder::start();
        let (gear, geometry, textures) = if self.bundles {
            let (own, dyes) = bundle_groups(item, &files, gear_file);
            let (own, dyes) = try_join(self.get_bundle(&own), async {
                if dyes.is_empty() {
                    Ok(Vec::new())
                } else {
                    self.get_bundle(&dyes).await
                }
            })
            .await?;
            let mut own = own.into_iter();
            let gear = own.next().unwrap_or_default();
            let geometry = own.by_ref().take(files.geometry.len()).collect();
            (gear, geometry, own.chain(dyes).collect())
        } else {
            let folders = Folders::of(item);
            let containers = try_join(
                try_join_all(files.geometry.iter().map(|f| self.get(folders.geometry, f))),
                try_join_all(files.textures.iter().map(|f| self.get(folders.textures, f))),
            );
            let (gear, (geometry, textures)) =
                try_join(self.get(folders.gear, gear_file), containers).await?;
            (gear, geometry, textures)
        };
        #[cfg(target_arch = "wasm32")]
        {
            let parsed = Parsed::new(body, item.game, &gear, &geometry)?;
            let used = parsed.used_textures();
            let encoded = encoded_files(&textures, &parsed.kept_textures(&used))?;
            let images = crate::web::decoder::decode_images(&textures, &used).await?;
            Ok(parsed.finish(item, images, encoded))
        }
        #[cfg(not(target_arch = "wasm32"))]
        LoadedItem::from_files(item, body, &gear, &geometry, &textures)
    }
}
