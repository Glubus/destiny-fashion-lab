//! Downloads and decodes everything an item needs before it reaches the
//! GPU: gear file, geometry containers, texture containers, plated textures.
//! Port of `TGXMLoader.loadItemFiles`, `parseGeometries` and `processPlates`.

use std::collections::{BTreeMap, HashMap, HashSet};

use futures_util::future::{try_join, try_join_all};
use serde::Deserialize;
use tgx::{
    Body, Container, DecodeOptions, Gear, GearAsset, Mesh, Part, Plate, RenderMetadata,
    TexturePlate,
};

use crate::Error;

/// Render stage of translucent parts.
pub(crate) const STAGE_TRANSPARENTS: u8 = 7;
/// Shader type of the hologram sheets of some class items.
pub(crate) const SHADER_HOLOGRAM: i32 = 2;
const GEAR_PATH: &str = "/common/destiny2_content/geometry/gear/";
const GEOMETRY_PATH: &str = "/common/destiny2_content/geometry/platform/mobile/geometry/";
const TEXTURE_PATH: &str = "/common/destiny2_content/geometry/platform/mobile/textures/";
/// The guardian skeleton lives on the Destiny 1 side of the CDN.
const ANIMATION_PATH: &str = "/common/destiny_content/animations/";
const SKELETON_FILE: &str = "destiny_player_skeleton.js";
/// An animation `name` is the file `destiny_player_animation_<name>.js`.
const ANIMATION_FILE_PREFIX: &str = "destiny_player_animation_";
/// Dye slot plates are stored at a quarter of their declared size.
const DYESLOT_PLATE_DIVIDER: u32 = 4;
/// Art arrangement used for armor, whose gear files have one class-agnostic set.
const ANY_CLASS: u32 = 0;

/// A catalog entry as served by `GET /api/items/{hash}`.
#[derive(Debug, Clone, Deserialize)]
pub struct CatalogItem {
    pub hash: u32,
    pub asset: GearAsset,
    /// Dye investment hash → armor dye channel.
    #[serde(default)]
    pub dye_slots: BTreeMap<u32, u8>,
}

/// An RGBA8 image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    fn empty(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            rgba: vec![0; width as usize * height as usize * 4],
        }
    }

    /// Decodes a PNG or JPEG file.
    ///
    /// # Errors
    /// Bytes that are no image of a supported format.
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let image = image::load_from_memory(bytes)?.into_rgba8();
        Ok(Self {
            width: image.width(),
            height: image.height(),
            rgba: image.into_raw(),
        })
    }

    /// Copies `source` with its top-left corner at `(x, y)`; whatever falls
    /// outside is dropped.
    fn blit(&mut self, source: &Self, x: u32, y: u32) {
        let width = source.width.min(self.width.saturating_sub(x)) as usize * 4;
        let rows = source.height.min(self.height.saturating_sub(y)) as usize;
        for row in 0..rows {
            let from = row * source.width as usize * 4;
            let to = ((y as usize + row) * self.width as usize + x as usize) * 4;
            self.rgba[to..to + width].copy_from_slice(&source.rgba[from..from + width]);
        }
    }
}

/// The plated textures of a geometry. Absent plates fall back to neutral
/// textures at render time.
#[derive(Debug, Clone, Default)]
pub struct Plates {
    pub diffuse: Option<Image>,
    pub normal: Option<Image>,
    pub gearstack: Option<Image>,
    pub dyeslot: Option<Image>,
}

impl Plates {
    fn compose(plate_set: &TexturePlate, images: &HashMap<String, Image>) -> Self {
        let plate = |kind: &str, divider: u32| {
            plate_set
                .plate_set
                .get(kind)
                .map(|plate| compose_plate(plate, divider, images))
        };
        Self {
            diffuse: plate("diffuse", 1),
            normal: plate("normal", 1),
            gearstack: plate("gearstack", 1),
            dyeslot: plate("dyeslot", DYESLOT_PLATE_DIVIDER),
        }
    }
}

/// An empty plate with each placed texture copied in. Missing textures are
/// skipped, like the original.
fn compose_plate(plate: &Plate, divider: u32, images: &HashMap<String, Image>) -> Image {
    let [width, height] = plate.plate_size.map(|s| s / divider);
    let mut out = Image::empty(width, height);
    for placement in &plate.texture_placements {
        if let Some(image) = images.get(&placement.texture_tag_name) {
            out.blit(image, placement.position_x, placement.position_y);
        }
    }
    out
}

/// One geometry container of an item, decoded.
#[derive(Debug, Clone)]
pub struct ItemGeometry {
    /// Hash of the art arrangement pattern the geometry belongs to.
    pub pattern: u32,
    pub meshes: Vec<Mesh>,
    /// `None` for geometries whose parts name their textures instead
    /// (gloves and collar shared by every gauntlet, for one).
    pub plates: Option<Plates>,
}

/// An item (armor, ornament or shader) ready to be uploaded.
#[derive(Debug, Clone)]
pub struct LoadedItem {
    pub gear: Gear,
    /// Dye investment hash → armor dye channel.
    pub dye_slots: BTreeMap<u32, u8>,
    /// Hashes of the art arrangement patterns drawn: what the item
    /// broadcasts to the other equipped items (see [`tgx::CoopTable`]).
    pub patterns: Vec<u32>,
    /// Empty for shaders.
    pub geometries: Vec<ItemGeometry>,
    /// The textures the item uses, by name: plate placements, the named
    /// textures of plate-less parts and the dyes' detail textures.
    pub images: HashMap<String, Image>,
    /// The other textures the parts of plated geometries name, still
    /// encoded: the game's own materials decode the ones they draw with
    /// ([`Self::image`]).
    pub encoded: HashMap<String, Vec<u8>>,
}

/// A wanted geometry container, decoded, with the plates to compose.
struct DecodedGeometry {
    pattern: u32,
    meshes: Vec<Mesh>,
    plates: Option<TexturePlate>,
}

impl DecodedGeometry {
    /// Texture names the geometry draws with: its plate placements, or
    /// without plates the textures its parts name.
    fn texture_names(&self) -> impl Iterator<Item = &str> {
        let placements = self
            .plates
            .iter()
            .flat_map(|set| set.plate_set.values())
            .flat_map(|plate| &plate.texture_placements)
            .map(|placement| placement.texture_tag_name.as_str());
        let named = self
            .meshes
            .iter()
            .flat_map(|mesh| &mesh.parts)
            .filter(|part| self.plates.is_none() || is_hologram(part))
            .flat_map(|part| &part.static_textures)
            .map(String::as_str);
        placements.chain(named)
    }
}

/// Whether a part is drawn as a hologram (translucent glow patterned by the
/// textures its shader names) rather than as dyed plate. Those textures are
/// decoded even though the geometry has plates.
pub(crate) fn is_hologram(part: &Part) -> bool {
    part.render_stages.contains(&STAGE_TRANSPARENTS) || part.shader_type == Some(SHADER_HOLOGRAM)
}

/// Detail textures of every dye of the gear file.
fn dye_texture_names(gear: &Gear) -> impl Iterator<Item = &str> {
    gear.default_dyes
        .iter()
        .chain(&gear.custom_dyes)
        .chain(&gear.locked_dyes)
        .flat_map(|dye| dye.textures.diffuse.iter().chain(&dye.textures.normal))
        .map(|texture| texture.name.as_str())
}

/// The files of `containers` named in `kept`, as they are.
fn encoded_files(
    containers: &[Vec<u8>],
    kept: &HashSet<&str>,
) -> Result<HashMap<String, Vec<u8>>, Error> {
    let mut encoded = HashMap::with_capacity(kept.len());
    for bytes in containers {
        for file in Container::parse(bytes)?.files() {
            if kept.contains(file.name) {
                encoded.insert(file.name.to_owned(), file.data.to_vec());
            }
        }
    }
    Ok(encoded)
}

/// Decodes the images of `containers` named in `used`; the others are
/// never decoded, which is most of the loading time otherwise.
fn decode_images(
    containers: &[Vec<u8>],
    used: &HashSet<&str>,
) -> Result<HashMap<String, Image>, Error> {
    let mut images = HashMap::with_capacity(used.len());
    for bytes in containers {
        for file in Container::parse(bytes)?.files() {
            if used.contains(file.name) {
                images.insert(file.name.to_owned(), Image::decode(file.data)?);
            }
        }
    }
    Ok(images)
}

impl LoadedItem {
    /// Decodes downloaded files. `geometry` and `textures` are container
    /// bytes, in any order.
    ///
    /// # Errors
    /// Malformed gear JSON, container, metadata or image.
    pub fn from_files(
        item: &CatalogItem,
        body: Body,
        gear: &[u8],
        geometry: &[Vec<u8>],
        textures: &[Vec<u8>],
    ) -> Result<Self, Error> {
        let parsed = Parsed::new(body, gear, geometry)?;
        let used = parsed.used_textures();
        let images = decode_images(textures, &used)?;
        let encoded = encoded_files(textures, &parsed.kept_textures(&used))?;
        Ok(parsed.finish(item, images, encoded))
    }

    /// The texture named `name`: decoded now when it was kept encoded.
    #[must_use]
    pub fn image(&self, name: &str) -> Option<std::borrow::Cow<'_, Image>> {
        if let Some(image) = self.images.get(name) {
            return Some(std::borrow::Cow::Borrowed(image));
        }
        let bytes = self.encoded.get(name)?;
        Image::decode(bytes).ok().map(std::borrow::Cow::Owned)
    }
}

/// An item's gear file and geometries, before its textures are decoded.
struct Parsed {
    gear: Gear,
    patterns: Vec<u32>,
    geometries: Vec<DecodedGeometry>,
}

impl Parsed {
    fn new(body: Body, gear: &[u8], geometry: &[Vec<u8>]) -> Result<Self, Error> {
        let gear: Gear = serde_json::from_slice(gear)?;
        // Wanted geometry → the pattern drawing it, the first one when
        // several share it.
        let mut wanted = HashMap::new();
        for pattern in gear.patterns(body, ANY_CLASS) {
            for identifier in &pattern.geometry_hashes {
                wanted.entry(identifier.as_str()).or_insert(pattern.hash);
            }
        }
        let mut geometries = Vec::new();
        for bytes in geometry {
            let container = Container::parse(bytes)?;
            let Some(&pattern) = wanted.get(container.identifier) else {
                continue;
            };
            let metadata = RenderMetadata::from_container(&container)?;
            // The original skips geometries without plates; their parts
            // name their textures, and the hands are among them.
            geometries.push(DecodedGeometry {
                pattern,
                meshes: tgx::decode_geometry(&container, &metadata, &DecodeOptions::default())?,
                plates: metadata.texture_plates.into_iter().next(),
            });
        }
        let patterns = gear.patterns(body, ANY_CLASS).map(|p| p.hash).collect();
        Ok(Self {
            gear,
            patterns,
            geometries,
        })
    }

    /// The names of the textures the parts of plated geometries name that
    /// are not among `used`: kept encoded for the game's own materials.
    fn kept_textures(&self, used: &HashSet<&str>) -> HashSet<&str> {
        self.geometries
            .iter()
            .filter(|geometry| geometry.plates.is_some())
            .flat_map(|geometry| &geometry.meshes)
            .flat_map(|mesh| &mesh.parts)
            .flat_map(|part| &part.static_textures)
            .map(String::as_str)
            .filter(|name| !used.contains(name))
            .collect()
    }

    /// The names of the textures the item draws with.
    fn used_textures(&self) -> HashSet<&str> {
        self.geometries
            .iter()
            .flat_map(DecodedGeometry::texture_names)
            .chain(dye_texture_names(&self.gear))
            .collect()
    }

    /// Composes the plates from `images`, the decoded used textures.
    fn finish(
        self,
        item: &CatalogItem,
        images: HashMap<String, Image>,
        encoded: HashMap<String, Vec<u8>>,
    ) -> LoadedItem {
        let geometries = self
            .geometries
            .into_iter()
            .map(|geometry| ItemGeometry {
                pattern: geometry.pattern,
                plates: geometry
                    .plates
                    .map(|plate_set| Plates::compose(&plate_set, &images)),
                meshes: geometry.meshes,
            })
            .collect();
        LoadedItem {
            gear: self.gear,
            dye_slots: item.dye_slots.clone(),
            patterns: self.patterns,
            geometries,
            images,
            encoded,
        }
    }
}

/// `file` of the CDN folder `folder`, as a bundle names it.
fn bundle_path(folder: &str, file: &str) -> String {
    format!("{}{file}", folder.trim_start_matches('/'))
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

    /// Downloads the files at `paths` (relative to the origin) in one
    /// bundle: each file is its length (`u32`, little-endian), then its
    /// bytes, in the order asked.
    async fn get_bundle(&self, paths: &[String]) -> Result<Vec<Vec<u8>>, Error> {
        let url = format!("{}/bundle?files={}", self.base_url, paths.join(","));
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
        if let Some(bytes) = crate::cache::get(&url).await {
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
        crate::cache::put(&url, &bytes);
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
            // The same grouping `load` asks for: the item's own files in one
            // bundle, the dyes most armor shares in another.
            let mut dyes = item.asset.dye_textures();
            dyes.sort_unstable();
            let own: Vec<String> = std::iter::once(bundle_path(GEAR_PATH, gear_file))
                .chain(files.geometry.iter().map(|f| bundle_path(GEOMETRY_PATH, f)))
                .chain(
                    files
                        .textures
                        .iter()
                        .filter(|f| dyes.binary_search(f).is_err())
                        .map(|f| bundle_path(TEXTURE_PATH, f)),
                )
                .collect();
            let dyes: Vec<String> = dyes.iter().map(|f| bundle_path(TEXTURE_PATH, f)).collect();
            for paths in [own, dyes] {
                if paths.is_empty() {
                    continue;
                }
                prefetch.files += 1;
                let url = format!("{}/bundle?files={}", self.base_url, paths.join(","));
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
        let own: Vec<String> = std::iter::once(bundle_path(GEAR_PATH, gear_file))
            .chain(files.geometry.iter().map(|f| bundle_path(GEOMETRY_PATH, f)))
            .chain(files.textures.iter().map(|f| bundle_path(TEXTURE_PATH, f)))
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
        crate::decoder::start();
        let (gear, geometry, textures) = if self.bundles {
            // The dye textures most armor shares come apart, sorted: the
            // same request for every piece, which the browser caches once.
            let mut dyes = item.asset.dye_textures();
            dyes.sort_unstable();
            let own: Vec<String> = std::iter::once(bundle_path(GEAR_PATH, gear_file))
                .chain(files.geometry.iter().map(|f| bundle_path(GEOMETRY_PATH, f)))
                .chain(
                    files
                        .textures
                        .iter()
                        .filter(|f| dyes.binary_search(f).is_err())
                        .map(|f| bundle_path(TEXTURE_PATH, f)),
                )
                .collect();
            let dyes: Vec<String> = dyes.iter().map(|f| bundle_path(TEXTURE_PATH, f)).collect();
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
            let containers = try_join(
                try_join_all(files.geometry.iter().map(|f| self.get(GEOMETRY_PATH, f))),
                try_join_all(files.textures.iter().map(|f| self.get(TEXTURE_PATH, f))),
            );
            let (gear, (geometry, textures)) =
                try_join(self.get(GEAR_PATH, gear_file), containers).await?;
            (gear, geometry, textures)
        };
        #[cfg(target_arch = "wasm32")]
        {
            let parsed = Parsed::new(body, &gear, &geometry)?;
            let used = parsed.used_textures();
            let encoded = encoded_files(&textures, &parsed.kept_textures(&used))?;
            let images = crate::decoder::decode_images(&textures, &used).await?;
            Ok(parsed.finish(item, images, encoded))
        }
        #[cfg(not(target_arch = "wasm32"))]
        LoadedItem::from_files(item, body, &gear, &geometry, &textures)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: u32, height: u32, value: u8) -> Image {
        Image {
            width,
            height,
            rgba: vec![value; width as usize * height as usize * 4],
        }
    }

    #[test]
    fn blits_and_clips_at_the_edges() {
        let mut plate = Image::empty(4, 4);
        plate.blit(&solid(2, 2, 9), 1, 1);
        plate.blit(&solid(3, 3, 7), 3, 3);
        let pixel = |x: usize, y: usize| plate.rgba[(y * 4 + x) * 4];
        assert_eq!(
            [pixel(0, 0), pixel(1, 1), pixel(2, 2), pixel(3, 3)],
            [0, 9, 9, 7]
        );
        assert_eq!(pixel(3, 1), 0);
    }

    #[test]
    fn dyeslot_plates_are_a_quarter_size() {
        let plate: TexturePlate = serde_json::from_value(serde_json::json!({
            "plate_set": {
                "diffuse": { "plate_index": 1, "plate_size": [8, 8], "texture_placements": [
                    { "texture_tag_name": "a", "position_x": 4, "position_y": 0, "texture_size_x": 2, "texture_size_y": 2 },
                    { "texture_tag_name": "missing", "position_x": 0, "position_y": 0, "texture_size_x": 2, "texture_size_y": 2 },
                ]},
                "dyeslot": { "plate_index": 1, "plate_size": [8, 8], "texture_placements": [] },
            },
        }))
        .expect("plate set");
        let images = HashMap::from([("a".to_owned(), solid(2, 2, 5))]);
        let plates = Plates::compose(&plate, &images);
        let diffuse = plates.diffuse.expect("diffuse plate");
        assert_eq!((diffuse.width, diffuse.height), (8, 8));
        assert_eq!(diffuse.rgba[4 * 4], 5);
        let dyeslot = plates.dyeslot.expect("dyeslot plate");
        assert_eq!((dyeslot.width, dyeslot.height), (2, 2));
        assert!(plates.normal.is_none());
    }
}

#[cfg(test)]
mod hologram_tests {
    use tgx::{DyeTarget, Mesh, Vertices};

    use super::*;

    fn part(stages: &[u8], shader_type: i32, textures: &[&str]) -> Part {
        Part {
            index: 0,
            start_index: 0,
            index_count: 3,
            triangles: vec![0, 1, 2],
            dye: DyeTarget {
                slot: 0,
                primary: true,
                investment_decal: false,
            },
            shader_type: Some(shader_type),
            static_textures: textures.iter().map(|&t| t.to_owned()).collect(),
            variant_shader_index: -1,
            flags: 0x4008,
            render_stages: stages.to_vec(),
            double_sided: false,
        }
    }

    fn geometry(plated: bool, parts: Vec<Part>) -> DecodedGeometry {
        DecodedGeometry {
            pattern: 0,
            meshes: vec![Mesh {
                vertices: Vertices::default(),
                parts,
                bounding_volume: None,
            }],
            plates: plated.then(|| {
                serde_json::from_value(serde_json::json!({ "plate_set": {} })).expect("plates")
            }),
        }
    }

    #[test]
    fn holograms_are_translucent_stage_parts_and_type_two_shaders() {
        assert!(is_hologram(&part(&[7], 8, &[])));
        assert!(is_hologram(&part(&[0], SHADER_HOLOGRAM, &[])));
        assert!(!is_hologram(&part(&[0], 7, &[])));
    }

    #[test]
    fn plated_geometries_only_name_the_textures_of_their_holograms() {
        let geometry = geometry(
            true,
            vec![
                part(&[0], 7, &["hood_dif"]),
                part(&[7], 8, &["glitch_dif", "warp"]),
            ],
        );
        let names: Vec<_> = geometry.texture_names().collect();
        assert_eq!(names, ["glitch_dif", "warp"]);
    }

    #[test]
    fn plate_less_geometries_name_every_part_texture() {
        let geometry = geometry(false, vec![part(&[0], 7, &["glove_dif", "glove_mrc"])]);
        assert_eq!(
            geometry.texture_names().collect::<Vec<_>>(),
            ["glove_dif", "glove_mrc"]
        );
    }
}
