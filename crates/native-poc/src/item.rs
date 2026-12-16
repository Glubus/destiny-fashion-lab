//! Loads a full armor set and a shader with the existing `viewer` CDN client
//! and TGX decoder, resolves the dye layers the way the web viewer does
//! (`tgx::resolve_dyes`), and turns every part into a textured batch for the
//! wgpu renderer.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::sync::Arc;
use std::time::Instant;

use crate::log::{detail, say};
use crate::store;
use futures_util::future::join_all;
use tgx::{
    Clip, CoopTable, DyeAnimations, DyeLayer, DyeSource, EffectTable, Layer, MaterialProperties,
    PartKey, Skeleton, resolve_dyes,
};
use viewer::{Body, CatalogItem, Image, ItemGeometry, LoadedItem, Plates};

pub const ORIGIN: &str = "https://d2fl.prism.am";

/// The game material of a part: the table's shader index, the part's own
/// textures by register, and the registers holding sRGB data.
#[derive(Clone)]
pub struct GameEffect {
    pub shader: usize,
    pub textures: Vec<(u8, Arc<Image>)>,
    pub srgb: u32,
    /// The table's effect (its program's constants) and the table itself.
    pub effect: tgx::Effect,
    pub table: Arc<tgx::EffectTable>,
}
/// "3 Connections": blue, pink and gray, custom dyes.
pub const DEFAULT_SHADER: u32 = 3554810766;
pub const DEFAULT_CLASS: &str = "titan";
/// Ammit AR2, an auto rifle: a long, readable silhouette in the hand.
pub const DEFAULT_WEAPON: u32 = 2_119_346_509;
/// What the weapon's name is called when its catalog entry fails: the hash.
pub fn default_weapon() -> u32 {
    DEFAULT_WEAPON
}
pub const SLOTS: [&str; 5] = ["helmet", "arms", "chest", "legs", "class_item"];

/// The cross-item rules, the animated dyes and the iridescence lookup, as the
/// web viewer reads them from `game-assets`.
const COOP: &[u8] = include_bytes!("../../../game-assets/coop.bin");
const DYE_ANIMATIONS: &[u8] = include_bytes!("../../../game-assets/dye-animations.bin");
const IRIDESCENCE: &[u8] = include_bytes!("../../../game-assets/iridescence-lookup.png");

const ALPHA_CLIP_FLAG: u32 = 0x8;
const STAGE_DECALS: u8 = 1;
const STAGE_TRANSPARENTS: u8 = 7;
const SHADER_HOLOGRAM: i32 = 2;

/// Whether the part's shading is one of the game's effect programs
/// (`effects.bin`, `shader_type`), which this POC does not port. Those are
/// the god-ray cards: drawn with the gear material they are opaque sheets
/// (the Warlock's shoulder), so they are skipped until the effect path is
/// ported (see `GAPS.md`).
fn needs_effect_shader(part: &tgx::Part) -> bool {
    part.render_stages.contains(&STAGE_TRANSPARENTS)
        && part.shader_type.is_some_and(|kind| kind != SHADER_HOLOGRAM)
}

/// Bone matrices the vertex shader can read, as `bones.wgsl` declares them.
pub const MAX_BONES: usize = 72;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 4],
    pub uv: [f32; 2],
    pub uv2: [f32; 2],
    pub slot: f32,
    /// Skeleton bones moving this vertex, and their weights.
    pub bones: [u16; 4],
    pub weights: [f32; 4],
}

#[derive(Clone)]
pub struct Detail {
    pub diffuse: Option<Arc<Image>>,
    pub normal: Option<Arc<Image>>,
}

/// Textures and dye layers shared by the batches of one geometry.
pub struct Material {
    pub diffuse: Option<Arc<Image>>,
    pub normal: Option<Arc<Image>>,
    pub gearstack: Option<Arc<Image>>,
    pub dyeslot: Option<Arc<Image>>,
    /// Armor, cloth, suit detail textures.
    pub details: [Detail; 3],
    /// Six dye layers: primary and secondary of each armor channel.
    pub layers: [DyeLayer; 6],
    /// Each armor channel's dye: investment hash and frozen properties, run
    /// by the animation of the hash.
    pub dyes: [Option<(u32, MaterialProperties)>; 3],
    /// Plate-less part (gloves, collar): its own textures, nothing dyes it.
    pub undyed: bool,
    /// The named texture a sheet draws with, for the audit.
    pub origin: Option<Origin>,
}

impl Material {
    /// The layers at `time` seconds: the animated dyes' programs run over
    /// their frozen properties, as the web viewer's `DyeSet::layers_at` does.
    #[must_use]
    pub fn layers_at(&self, animations: Option<&DyeAnimations>, time: f32) -> [DyeLayer; 6] {
        let mut layers = self.layers;
        for (channel, dye) in self.dyes.iter().enumerate() {
            let Some((hash, properties)) = dye else {
                continue;
            };
            let mut properties = properties.clone();
            if let Some(program) = animations.and_then(|animations| animations.get(*hash)) {
                program.run(time, &mut properties);
            }
            layers[channel * 2] = properties.layer(Layer::Primary);
            layers[channel * 2 + 1] = properties.layer(Layer::Secondary);
        }
        layers
    }
}

/// Which queue a batch is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Plates and cut-out parts: depth written, alpha clipped.
    Opaque,
    /// Decals drawn over the plate they decorate: no depth write.
    Decal,
    /// Glows and hologram sheets: no depth write, farthest batch first.
    Transparent,
}

/// Where a batch's material came from: the geometry's plate atlas, or the
/// textures its parts name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Plates,
    Named(Vec<String>),
}

impl Origin {
    /// For the batch audit table.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Plates => "plates".to_owned(),
            Self::Named(names) => names.join(" "),
        }
    }
}

#[derive(Clone)]
pub struct Batch {
    pub vertices: Vec<Vertex>,
    /// A weapon: rigid, posed on the CPU by the grip bone each frame.
    pub weapon: bool,
    /// The game program the part draws with, when the effect table has one.
    pub game: Option<GameEffect>,
    pub material: Arc<Material>,
    pub stage: Stage,
    /// Opaque batches only: discard texels below half alpha.
    pub alpha_clip: bool,
    /// Stage-7 card: unlit, the dye's glow on the texture, added to the
    /// framebuffer (`gear_emissive.frag`).
    pub emissive: bool,
    /// Audit: the item (slot label) and geometry index it came from, and
    /// where its material came from.
    pub item: String,
    pub geometry: usize,
    pub origin: Origin,
}

#[derive(Clone)]
pub struct Scene {
    pub name: String,
    /// What each armor slot wears: the catalog entry the load picked, with
    /// its name and icon, so the shell's tiles show it.
    pub worn: [Option<Worn>; 5],
    /// The shader worn, as the catalog lists it.
    pub shader: Option<Worn>,
    /// The weapon in hand, as the catalog lists it.
    pub weapon_entry: Option<Worn>,
    pub batches: Vec<Batch>,
    pub min: [f32; 3],
    pub max: [f32; 3],
    /// The animated dyes of the equipment, when their hashes have programs.
    pub animations: Option<Arc<DyeAnimations>>,
    /// The iridescence lookup and the rows of it that hold data; `None`
    /// when it is not used.
    pub iridescence: Option<(Arc<Image>, [u32; 4])>,
    /// The guardian rig, and the clip played on it.
    pub skeleton: Option<Arc<Skeleton>>,
    pub clip: Option<Arc<Clip>>,
    /// The pose the skeleton stands in when no clip plays; `None` is the
    /// bind pose.
    pub pose: Option<viewer::Pose>,
    /// The game's effect table, when one was parsed.
    pub table: Option<Arc<EffectTable>>,
    /// The weapon's batches, mounted on the grip bone; empty without one.
    pub weapon: Vec<usize>,
    pub weapon_name: Option<String>,
}

/// A part still open for the next stage: its material and its five queues.
type OpenPart = (Arc<Material>, [Option<Vec<Vertex>>; 5]);

/// A catalog entry a slot wears, for the shell's tiles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worn {
    pub hash: u32,
    pub name: String,
    /// The item's icon path in the catalog (`/common/destiny2_content/icons/…`).
    pub icon: Option<String>,
}

/// Loads the guardian rig and one animation clip, for the Pose tab's
/// animations: the animation is chosen after the scene is on stage.
///
/// # Errors
/// A download failure, or a clip that does not fit the skeleton.
pub fn load_animation(
    origin: &str,
    clip: &str,
) -> Result<(Arc<Skeleton>, Arc<Clip>), Box<dyn Error>> {
    let origin = origin.trim_end_matches('/');
    let rt = runtime()?;
    rt.block_on(async move {
        let cdn = store::net().cdn(origin);
        let skeleton = cdn.skeleton().await?;
        let animation = cdn.animation(clip, &skeleton).await?;
        Ok::<_, viewer::Error>((Arc::new(skeleton), Arc::new(animation)))
    })
    .map_err(Into::into)
}

/// Loads a weapon through the same catalog and CDN path as the armor and
/// appends its batches to `scene`, mounted on the grip bone by the renderer.
/// The weapon's own skin weights are zeroed: the web mounts it rigidly on a
/// rest pose, so its bones do nothing.
pub fn load_weapon(
    hash: u32,
    shader_hash: u32,
    origin: &str,
    scene: &mut Scene,
    table: &Arc<EffectTable>,
    audit: bool,
) -> Result<String, Box<dyn Error>> {
    let origin = origin.trim_end_matches('/');
    let started = Instant::now();
    let rt = runtime()?;
    let (name, icon, shader_icon, weapon, shader) = rt.block_on(async move {
        let net = store::net();
        let (name, icon, item) =
            parse_item(&net.text(&format!("{origin}/api/items/{hash}")).await?)?;
        let shader = if shader_hash == 0 {
            None
        } else {
            Some(parse_item(
                &net.text(&format!("{origin}/api/items/{shader_hash}"))
                    .await?,
            )?)
        };
        let cdn = net.cdn(origin);
        let loaded = cdn.load(&item, Body::Male).await?;
        let shader_icon = shader.as_ref().and_then(|(_, icon, _)| icon.clone());
        let shader = match shader {
            Some((name, _, item)) => Some((name, cdn.load(&item, Body::Male).await?)),
            None => None,
        };
        Ok::<_, Box<dyn Error>>((name, icon, shader_icon, loaded, shader))
    })?;
    let (name, loaded, shader) = (name, weapon, shader);
    let shader_item = shader.as_ref().map(|(_, loaded)| loaded);
    let shader_name = shader
        .as_ref()
        .map_or_else(|| "no shader".to_owned(), |(name, _)| name.clone());
    scene.weapon_entry = Some(Worn {
        hash,
        name: name.clone(),
        icon,
    });
    if shader_hash != 0 {
        scene.shader = Some(Worn {
            hash: shader_hash,
            name: shader_name.clone(),
            icon: shader_icon,
        });
    }
    let animations = match DyeAnimations::parse(DYE_ANIMATIONS) {
        Ok(animations) => Some(Arc::new(animations)),
        Err(_) => None,
    };
    let _ = animations;
    let coop = Coop {
        broadcast: HashSet::new(),
        table: None,
    };
    let mut textures = HashMap::new();
    let mut build = Build::default();
    let resolved = resolve(&loaded, shader_item, &mut textures);
    push_item(
        &mut build,
        &loaded,
        &resolved,
        &coop,
        &mut textures,
        &name,
        audit.then(|| table.as_ref()),
        table,
    );
    for batch in &mut build.batches {
        batch.weapon = true;
        for vertex in &mut batch.vertices {
            vertex.bones = [0; 4];
            vertex.weights = [0.0; 4];
        }
    }
    let triangles: usize = build
        .batches
        .iter()
        .map(|batch| batch.vertices.len() / 3)
        .sum();
    let count = build.batches.len();
    let first = scene.batches.len();
    scene.batches.extend(build.batches);
    scene.weapon = (first..first + count).collect();
    scene.weapon_name = Some(format!("{name} + {shader_name}"));
    say!(
        "{name} + {shader_name}: load {:.2} s, {triangles} triangles, {count} batches",
        started.elapsed().as_secs_f32()
    );
    Ok(name)
}

fn runtime() -> Result<tokio::runtime::Runtime, Box<dyn Error>> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?)
}

/// The API sends the catalog entry plus `name` and presentation fields; the
/// catalog item is parsed from the same value (flattening breaks string map
/// keys like `dye_slots`).
pub(crate) fn parse_item(
    body: &str,
) -> Result<(String, Option<String>, CatalogItem), serde_json::Error> {
    let value: serde_json::Value = serde_json::from_str(body)?;
    let name = value
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let icon = value
        .get("icon")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    Ok((name, icon, serde_json::from_value(value)?))
}

#[derive(serde::Deserialize)]
struct CatalogPage {
    items: Vec<CatalogEntry>,
}

#[derive(serde::Deserialize)]
struct CatalogEntry {
    hash: u32,
}

/// Downloads and decodes the armor set of `class` plus `shader_hash` (`0`
/// for no shader). `origin` is the site serving the catalog API and the
/// `/cdn` bundle endpoint. `items` replaces the entry the catalog would pick
/// for a slot, by slot name; with `iridescence` off, iridescent dyes are
/// drawn as plain ones.
#[expect(
    clippy::too_many_arguments,
    reason = "a load's knobs, as the shell and the command line hand them over"
)]
pub fn load(
    class: &str,
    shader_hash: u32,
    origin: &str,
    items: &[(String, u32)],
    iridescence: bool,
    clip: Option<&str>,
    // Load the rig even without a clip: a weapon needs the grip bone.
    rig: bool,
    // Draw the parts with a game program where the table has one.
    game_shaders: bool,
    // Print every part's provenance and write the programs' sources.
    _audit: bool,
) -> Result<Scene, Box<dyn Error>> {
    let origin = origin.trim_end_matches('/');
    let rt = runtime()?;
    let started = Instant::now();

    let (armor, shader, animation) = rt.block_on(async move {
        let net = store::net();
        let mut armor = Vec::new();
        for slot in SLOTS {
            let hash = match items.iter().find(|(name, _)| name == slot) {
                Some((_, hash)) => *hash,
                None => {
                    let url = format!(
                        "{origin}/api/catalog?kind=armor&class={class}&slot={slot}&page_size=1&exotic=false"
                    );
                    let page: CatalogPage = serde_json::from_str(&net.text(&url).await?)?;
                    page.items[0].hash
                }
            };
            let (name, icon, item) =
                parse_item(&net.text(&format!("{origin}/api/items/{hash}")).await?)?;
            armor.push((name, icon, hash, item));
        }
        let shader = if shader_hash == 0 {
            None
        } else {
            Some(parse_item(
                &net.text(&format!("{origin}/api/items/{shader_hash}")).await?,
            )?)
        };
        let cdn = net.cdn(origin);
        let armors = join_all(armor.iter().map(|(name, icon, hash, item)| {
            let cdn = cdn.clone();
            let name = name.clone();
            let icon = icon.clone();
            async move {
                let loaded = cdn.load(item, Body::Male).await?;
                Ok::<_, viewer::Error>((name, icon, *hash, loaded))
            }
        }));
        let shader_future = async {
            match &shader {
                Some((name, icon, item)) => {
                    let loaded = cdn.load(item, Body::Male).await?;
                    Ok::<_, viewer::Error>(Some((name.clone(), icon.clone(), loaded)))
                }
                None => Ok(None),
            }
        };
        // The rig downloads while the items do: a clip is a megabyte of
        // keyframes, and waiting for it after the armor would add its whole
        // latency to the load.
        let animation = async {
            if clip.is_none() && !rig {
                return Ok(None);
            }
            let skeleton = cdn.skeleton().await?;
            let clip = match clip {
                Some(name) => Some(cdn.animation(name, &skeleton).await?),
                None => None,
            };
            Ok::<_, viewer::Error>(Some((skeleton, clip)))
        };
        let (armor_results, shader, animation) =
            futures_util::future::join3(armors, shader_future, animation).await;
        let armor = armor_results.into_iter().collect::<Result<Vec<_>, _>>()?;
        let shader = shader?;
        let animation = animation?;
        Ok::<_, Box<dyn Error>>((armor, shader, animation))
    })?;
    let loaded_in = started.elapsed();

    let shader_item = shader.as_ref().map(|(_, _, loaded)| loaded);
    let shader_name = shader
        .as_ref()
        .map_or_else(|| "no shader".to_owned(), |(name, _, _)| name.clone());
    let shader_worn = shader.as_ref().map(|(name, icon, _)| Worn {
        hash: shader_hash,
        name: name.clone(),
        icon: icon.clone(),
    });
    let worn: [Option<Worn>; 5] = std::array::from_fn(|slot| {
        armor.get(slot).map(|(name, icon, hash, _)| Worn {
            hash: *hash,
            name: name.clone(),
            icon: icon.clone(),
        })
    });

    let animations = match DyeAnimations::parse(DYE_ANIMATIONS) {
        Ok(animations) => Some(Arc::new(animations)),
        Err(error) => {
            detail!("dye animations: {error}");
            None
        }
    };
    let lookup = if iridescence {
        match Image::decode(IRIDESCENCE) {
            Ok(image) => Some(Arc::new(image)),
            Err(error) => {
                detail!("iridescence lookup: {error}");
                None
            }
        }
    } else {
        None
    };
    let coop = match CoopTable::parse(COOP) {
        Ok(table) => Some(table),
        Err(error) => {
            detail!("coop table: {error}");
            None
        }
    };
    let coop = Coop {
        broadcast: coop.as_ref().map_or_else(HashSet::new, |table| {
            armor
                .iter()
                .flat_map(|(_, _, _, loaded)| loaded.patterns.iter())
                .flat_map(|pattern| table.broadcasts(*pattern))
                .copied()
                .collect()
        }),
        table: coop.as_ref(),
    };

    // The audit asks the game's effect table which parts the web draws with
    // the game's own shaders, rather than the ported gear material.
    let table: Arc<EffectTable> = match std::fs::read("game-assets/effects.bin")
        .ok()
        .and_then(|bytes| EffectTable::parse(&bytes).ok())
    {
        Some(table) => Arc::new(table),
        None => {
            detail!("effect table: game-assets/effects.bin not parsed");
            Arc::new(EffectTable::default())
        }
    };
    let effects = (game_shaders || _audit).then(|| table.as_ref());
    if let Some(effects) = &effects {
        detail!("effect table: {} shaders", effects.shader_count());
    }
    let mut textures = HashMap::new();
    let mut build = Build::default();
    let mut labels = Vec::new();
    let mut animated = Vec::new();
    let mut iridescence_ids = Vec::new();
    for (label, _icon, _hash, loaded) in &armor {
        let resolved = resolve(loaded, shader_item, &mut textures);
        animated.extend(resolved.dyes.iter().flatten().map(|(hash, _)| *hash));
        iridescence_ids.extend(
            resolved
                .layers
                .iter()
                .map(|layer| layer.advanced_params[0].round() as i32)
                .filter(|id| *id > 0),
        );
        push_item(
            &mut build,
            loaded,
            &resolved,
            &coop,
            &mut textures,
            label,
            effects,
            &table,
        );
        labels.push(label.clone());
    }
    if !build.min[0].is_finite() {
        build.min = [-0.5, -0.5, -0.5];
        build.max = [0.5, 0.5, 0.5];
    }
    let triangles = build.counts[0] + build.counts[1] + build.counts[2];
    if let Some(animations) = &animations {
        animated.retain(|hash| animations.get(*hash).is_some());
        animated.sort_unstable();
        animated.dedup();
    }

    say!(
        "{} + {shader_name}: load {:.2} s, {triangles} triangles, {} batches",
        labels.join(", "),
        loaded_in.as_secs_f32(),
        build.batches.len()
    );
    detail!(
        "stages: {} opaque, {} decal, {} transparent, {} plate-less triangles",
        build.counts[0],
        build.counts[1],
        build.counts[2],
        build.counts[3]
    );
    detail!(
        "dyes: animated investment hashes {animated:?}, iridescence ids {iridescence_ids:?}, lookup rows {:?}",
        lookup.as_ref().map(|image| known_rows(image))
    );
    if let Some((skeleton, clip)) = &animation {
        match clip {
            Some(clip) => detail!(
                "rig: {} bones, clip {:.2} s ({} frames at {:.0} fps), {} vertices without a weight",
                skeleton.bones.len(),
                clip.duration(),
                clip.frame_count(),
                tgx::FRAME_RATE,
                build.zero_weight
            ),
            None => detail!(
                "rig: {} bones, bind pose, {} vertices without a weight",
                skeleton.bones.len(),
                build.zero_weight
            ),
        }
    }
    detail!(
        "coop: {} broadcast channels, {} parts dropped",
        coop.broadcast.len(),
        build.coop_dropped
    );
    detail!(
        "effect cards: {} triangles skipped (game shaders not ported)",
        build.effect_dropped
    );
    detail!(
        "sheets: {} triangles with their own pattern, {} skipped (no pattern)",
        build.sheet_drawn,
        build.sheet_flat
    );
    let stages: Vec<String> = build
        .stage_parts
        .iter()
        .enumerate()
        .filter(|(_, parts)| **parts > 0)
        .map(|(stage, parts)| {
            format!(
                "stage {stage}: {parts} parts, {} triangles",
                build.stage_triangles[stage]
            )
        })
        .collect();
    detail!("stages in data: [{}]", stages.join("; "));
    Ok(Scene {
        name: format!("{class} set — {shader_name}"),
        worn,
        shader: shader_worn,
        weapon_entry: None,
        batches: build.batches,
        min: build.min,
        max: build.max,
        animations: animations.filter(|_| !animated.is_empty()),
        iridescence: lookup.map(|image| {
            let rows = known_rows(&image);
            (image, rows)
        }),
        skeleton: animation
            .as_ref()
            .map(|(skeleton, _)| Arc::new(skeleton.clone())),
        clip: animation
            .as_ref()
            .and_then(|(_, clip)| clip.clone())
            .map(Arc::new),
        pose: None,
        table: Some(table.clone()),
        weapon: Vec::new(),
        weapon_name: None,
    })
}

/// What the set adds up to while its items are pushed.
#[derive(Default)]
struct Build {
    batches: Vec<Batch>,
    min: [f32; 3],
    max: [f32; 3],
    /// Opaque, decal, transparent triangles, then the plate-less share.
    counts: [usize; 4],
    /// Parts dropped by the cross-item rules.
    coop_dropped: usize,
    /// Triangles of the game-shader cards left out.
    effect_dropped: usize,
    /// Vertices whose bones carry no weight.
    zero_weight: usize,
    /// Sheet triangles drawn with the pattern they name.
    sheet_drawn: usize,
    /// Sheet triangles left out for naming no pattern at all.
    sheet_flat: usize,
    /// Parts listing each render stage, and their triangles: the decal audit.
    stage_parts: [usize; 8],
    stage_triangles: [usize; 8],
}

/// The cross-item rules and the channels the equipped set broadcasts.
struct Coop<'a> {
    table: Option<&'a CoopTable>,
    broadcast: HashSet<u32>,
}

impl Coop<'_> {
    /// Whether every channel the part reads is broadcast: a part whose
    /// partner is not equipped is dropped (see [`tgx::CoopTable`]).
    fn draws(&self, pattern: u32, part: &tgx::Part) -> bool {
        let Some(table) = self.table else {
            return true;
        };
        let key = PartKey {
            pattern,
            start_index: part.start_index,
            index_count: part.index_count,
        };
        table
            .needs(&key)
            .iter()
            .all(|channel| self.broadcast.contains(channel))
    }
}

/// Rows of an iridescence lookup (128 rows, one per id) that hold data: a
/// row with pure magenta in it is filler for an id nobody knows.
fn known_rows(image: &Image) -> [u32; 4] {
    let width = image.width as usize;
    let mut rows = [0u32; 4];
    for (row, pixels) in image.rgba.chunks_exact(width * 4).take(128).enumerate() {
        let filler = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[0] > 230 && pixel[1] < 25 && pixel[2] > 230);
        if !filler {
            rows[row / 32] |= 1 << (row % 32);
        }
    }
    rows
}

struct Resolved {
    layers: [DyeLayer; 6],
    details: [Detail; 3],
    dyes: [Option<(u32, MaterialProperties)>; 3],
}

/// One decoded image per `(item, name)` pair: every batch naming the same
/// dye detail texture shares the `Arc`, so the renderer uploads it once.
type Textures = HashMap<(usize, String), Arc<Image>>;

/// The item's own image `name`, decoded once and shared.
fn item_image(item: &LoadedItem, name: &str, textures: &mut Textures) -> Option<Arc<Image>> {
    let key = (std::ptr::from_ref(item) as usize, name.to_owned());
    if let Some(image) = textures.get(&key) {
        return Some(image.clone());
    }
    let image = Arc::new(
        item.images
            .get(name)
            .cloned()
            .or_else(|| item.image(name).map(|image| image.into_owned()))?,
    );
    textures.insert(key, image.clone());
    Some(image)
}

/// The shader's textures first, then the item's; images kept encoded are
/// decoded on demand.
fn lookup_image(
    shader: Option<&LoadedItem>,
    item: &LoadedItem,
    name: &str,
    textures: &mut Textures,
) -> Option<Arc<Image>> {
    let has =
        |loaded: &LoadedItem| loaded.images.contains_key(name) || loaded.encoded.contains_key(name);
    let owner = match shader {
        Some(shader) if has(shader) => shader,
        _ => item,
    };
    let key = (std::ptr::from_ref(owner) as usize, name.to_owned());
    if let Some(image) = textures.get(&key) {
        return Some(image.clone());
    }
    let image = owner
        .images
        .get(name)
        .cloned()
        .or_else(|| owner.image(name).map(|image| image.into_owned()))?;
    let image = Arc::new(image);
    textures.insert(key, image.clone());
    Some(image)
}

fn resolve(item: &LoadedItem, shader: Option<&LoadedItem>, textures: &mut Textures) -> Resolved {
    let item_source = DyeSource {
        gear: &item.gear,
        channels: &item.dye_slots,
    };
    let shader_source = shader.map(|shader| DyeSource {
        gear: &shader.gear,
        channels: &shader.dye_slots,
    });
    let resolved = resolve_dyes(item_source, shader_source);
    let mut layers = [DyeLayer::default(); 6];
    for (channel, dye) in resolved.iter().enumerate() {
        if let Some(dye) = dye {
            layers[channel * 2] = dye.material_properties.layer(Layer::Primary);
            layers[channel * 2 + 1] = dye.material_properties.layer(Layer::Secondary);
        }
    }
    let details = resolved.map(|dye| {
        let diffuse = dye
            .and_then(|d| d.textures.diffuse.as_ref())
            .map(|texture| texture.name.as_str())
            .and_then(|name| lookup_image(shader, item, name, textures));
        let normal = dye
            .and_then(|d| d.textures.normal.as_ref())
            .map(|texture| texture.name.as_str())
            .and_then(|name| lookup_image(shader, item, name, textures));
        Detail { diffuse, normal }
    });
    let dyes =
        resolved.map(|dye| dye.map(|dye| (dye.investment_hash, dye.material_properties.clone())));
    Resolved {
        layers,
        details,
        dyes,
    }
}

/// Which queue the part is drawn in, whether its texels cut out below half
/// alpha, and whether it is an unlit glow card: stage 7 cards add their
/// emissive colour, the alpha-clipped hologram sheets blend, stage 1 decals
/// blend over their plate, everything else is opaque with the alpha clip the
/// part carries.
fn stage_of(part: &tgx::Part) -> (Stage, bool, bool) {
    let hologram = part.flags & ALPHA_CLIP_FLAG != 0 && part.shader_type == Some(SHADER_HOLOGRAM);
    if part.render_stages.contains(&STAGE_TRANSPARENTS) {
        return (Stage::Transparent, false, true);
    }
    if hologram {
        // `Shading::Hologram`: a glyph sheet, also unlit and premultiplied.
        return (Stage::Transparent, false, true);
    }
    if part.render_stages.contains(&STAGE_DECALS) {
        return (Stage::Decal, false, false);
    }
    (Stage::Opaque, part.flags & ALPHA_CLIP_FLAG != 0, false)
}

/// Queue, clip flag and emissive flag to a bucket: opaque, opaque clipped,
/// decals, transparents, glow cards.
fn bucket_of(stage: Stage, alpha_clip: bool, emissive: bool) -> usize {
    match (stage, alpha_clip, emissive) {
        (Stage::Opaque, false, _) => 0,
        (Stage::Opaque, true, _) => 1,
        (Stage::Decal, _, _) => 2,
        (Stage::Transparent, _, false) => 3,
        (Stage::Transparent, _, true) => 4,
    }
}

fn bucket_parts(bucket: usize) -> (Stage, bool, bool) {
    match bucket {
        0 => (Stage::Opaque, false, false),
        1 => (Stage::Opaque, true, false),
        2 => (Stage::Decal, false, false),
        3 => (Stage::Transparent, false, false),
        _ => (Stage::Transparent, false, true),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "a part's carriers: the build, the resolved material set and the tables"
)]
fn push_item(
    build: &mut Build,
    item: &LoadedItem,
    resolved: &Resolved,
    coop: &Coop,
    textures: &mut Textures,
    label: &str,
    effects: Option<&EffectTable>,
    table: &Arc<EffectTable>,
) {
    for (index, geometry) in item.geometries.iter().enumerate() {
        // Every part, and the stages the data lists for it: the decal audit.
        for mesh in &geometry.meshes {
            for part in &mesh.parts {
                let triangles = part.triangles.len() / 3;
                for stage in &part.render_stages {
                    if let Some(slot) = build.stage_parts.get_mut(usize::from(*stage)) {
                        *slot += 1;
                        build.stage_triangles[usize::from(*stage)] += triangles;
                    }
                }
            }
        }
        match &geometry.plates {
            Some(plates) => {
                push_plated(
                    build, item, geometry, index, plates, resolved, coop, textures, label, effects,
                    table,
                );
            }
            None => push_plate_less(
                build, item, geometry, index, resolved, coop, textures, label,
            ),
        }
    }
}

#[allow(clippy::too_many_arguments, reason = "the audit needs its provenance")]
fn push_plated(
    build: &mut Build,
    item: &LoadedItem,
    geometry: &ItemGeometry,
    geometry_index: usize,
    plates: &Plates,
    resolved: &Resolved,
    coop: &Coop,
    textures: &mut Textures,
    label: &str,
    effects: Option<&EffectTable>,
    table: &Arc<EffectTable>,
) {
    let audit = effects.is_some();
    let material = Arc::new(Material {
        diffuse: plates.diffuse.clone().map(Arc::new),
        normal: plates.normal.clone().map(Arc::new),
        gearstack: plates.gearstack.clone().map(Arc::new),
        dyeslot: plates.dyeslot.clone().map(Arc::new),
        details: resolved.details.clone(),
        layers: resolved.layers,
        dyes: resolved.dyes.clone(),
        undyed: false,
        origin: None,
    });
    let mut open: Vec<OpenPart> = Vec::new();
    // Glyph sheets, by the texture they name.
    let mut sheets: HashMap<String, Arc<Material>> = HashMap::new();
    // The geometry's game material: the effect of its parts, when they all
    // share one (the head items' shell is a single part).
    let mut game: Option<GameEffect> = None;
    if let Some(effects) = effects {
        let mut found: Option<(usize, Vec<u8>, u32)> = None;
        let mut effect_for: Option<tgx::Effect> = None;
        let mut mixed = false;
        for mesh in &geometry.meshes {
            for part in &mesh.parts {
                if !coop.draws(geometry.pattern, part) || needs_effect_shader(part) {
                    continue;
                }
                let key = PartKey {
                    pattern: geometry.pattern,
                    start_index: part.start_index,
                    index_count: part.index_count,
                };
                for effect in effects.effects(&key) {
                    let registers: Vec<(u8, bool)> = effect
                        .textures
                        .iter()
                        .map(|texture| (texture.register, texture.srgb))
                        .collect();
                    let candidate = (
                        effect.shader,
                        effect
                            .textures
                            .iter()
                            .map(|texture| texture.register)
                            .collect(),
                        crate::game::srgb(&registers),
                    );
                    match &found {
                        Some(known) if known.0 != candidate.0 => mixed = true,
                        Some(_) => {}
                        None => found = Some(candidate),
                    }
                    effect_for = Some(effect.clone());
                }
            }
        }
        if let Some((shader, registers, srgb)) = found.filter(|_| !mixed) {
            // The part's own textures, in the effect's register order.
            let mut own = Vec::new();
            for mesh in &geometry.meshes {
                for part in &mesh.parts {
                    let key = PartKey {
                        pattern: geometry.pattern,
                        start_index: part.start_index,
                        index_count: part.index_count,
                    };
                    if effects.effects(&key).is_empty() {
                        continue;
                    }
                    for (position, register) in registers.iter().enumerate() {
                        if let Some(name) = part.static_textures.get(position)
                            && let Some(image) = item_image(item, name, textures)
                        {
                            own.push((*register, image));
                        }
                    }
                }
            }
            if let Some(effect) = effect_for {
                game = Some(GameEffect {
                    shader,
                    textures: own,
                    srgb,
                    effect,
                    table: table.clone(),
                });
            }
        }
    }
    for mesh in &geometry.meshes {
        for part in &mesh.parts {
            if !coop.draws(geometry.pattern, part) {
                build.coop_dropped += 1;
                continue;
            }
            if needs_effect_shader(part) {
                build.effect_dropped += part.triangles.len() / 3;
                continue;
            }
            let (stage, alpha_clip, emissive) = stage_of(part);
            if audit {
                // Every part, with what would name it: the batch audit's
                // ground truth.
                let mut low = [f32::INFINITY; 3];
                let mut high = [f32::NEG_INFINITY; 3];
                for &index in &part.triangles {
                    if let Some(position) = mesh.vertices.positions.get(index as usize) {
                        for axis in 0..3 {
                            low[axis] = low[axis].min(position[axis]);
                            high[axis] = high[axis].max(position[axis]);
                        }
                    }
                }
                let key = PartKey {
                    pattern: geometry.pattern,
                    start_index: part.start_index,
                    index_count: part.index_count,
                };
                let game: Vec<String> = effects.map_or_else(Vec::new, |effects| {
                    effects
                        .effects(&key)
                        .iter()
                        .map(|effect| {
                            let source = effects.source(effect.shader);
                            let mut buffers = Vec::new();
                            let mut registers = Vec::new();
                            for line in source.lines() {
                                if let Some(rest) = line.strip_prefix("uniform vec4 cb")
                                    && let Some((slot, rest)) = rest.split_once('[')
                                    && let Some((len, _)) = rest.split_once(']')
                                {
                                    buffers.push(format!("cb{slot}[{len}]"));
                                } else if let Some(rest) = line.strip_prefix("uniform sampler2D t")
                                {
                                    registers.push(format!("t{}", rest.trim_end_matches(';')));
                                }
                            }
                            let mut features = Vec::new();
                            if effect.animated() {
                                features.push("animated constants");
                            }
                            for (needle, label) in [
                                ("discard", "alpha test"),
                                ("vSlot", "dye slot read"),
                                ("gamePlates", "plates"),
                                ("gameDetails", "detail array"),
                                ("uvs2", "second uv"),
                                ("vColor", "vertex color"),
                                ("0.5, 0.5, 1.0", "unset"),
                            ] {
                                if source.contains(needle) {
                                    features.push(label);
                                }
                            }
                            format!(
                                "{:?} shader {} buffers [{}] textures [{}] features [{}], {} lines",
                                effect.stage,
                                effect.shader,
                                buffers.join(" "),
                                registers.join(" "),
                                features.join(", "),
                                source.lines().count(),
                            )
                        })
                        .collect()
                });
                if let Some(effects) = effects {
                    for effect in effects.effects(&key) {
                        let dir = "target/native-poc/effects";
                        let _ = std::fs::create_dir_all(dir);
                        let _ = std::fs::write(
                            format!("{dir}/shader-{:05}.glsl", effect.shader),
                            effects.source(effect.shader),
                        );
                    }
                }
                // Flatness: the share of the part's triangles in its biggest
                // family of near-parallel normals (a card is one family over
                // one plane), and the part's thickness along that normal.
                let mut families: Vec<(usize, [f32; 3], f32, f32)> = Vec::new();
                let mut area = 0.0f32;
                for tri in part.triangles.as_chunks::<3>().0 {
                    let point = |index: u32| {
                        mesh.vertices
                            .positions
                            .get(index as usize)
                            .copied()
                            .unwrap_or([0.0; 3])
                    };
                    let (a, b, c) = (point(tri[0]), point(tri[1]), point(tri[2]));
                    let (u, v) = (
                        [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
                        [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
                    );
                    let cross = [
                        u[1] * v[2] - u[2] * v[1],
                        u[2] * v[0] - u[0] * v[2],
                        u[0] * v[1] - u[1] * v[0],
                    ];
                    let length =
                        (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
                    let half = length * 0.5;
                    area += half;
                    let Some(normal) = (length > 1e-9)
                        .then(|| [cross[0] / length, cross[1] / length, cross[2] / length])
                    else {
                        continue;
                    };
                    if let Some(family) = families.iter_mut().find(|(_, axis, _, _)| {
                        axis[0] * normal[0] + axis[1] * normal[1] + axis[2] * normal[2] > 0.9962
                    }) {
                        family.0 += 1;
                        family.2 += half;
                    } else {
                        let along = a[0] * normal[0] + a[1] * normal[1] + a[2] * normal[2];
                        families.push((1, normal, half, along));
                    }
                }
                families.sort_by(|a, b| b.2.total_cmp(&a.2));
                let total_area = area.max(1e-9);
                let flat: Vec<String> = families
                    .iter()
                    .take(3)
                    .map(|(count, normal, area, along)| {
                        format!(
                            "{count} tri {:.0}% of the area, n {:.2}/{:.2}/{:.2}, plane at {along:.3}",
                            100.0 * area / total_area,
                            normal[0],
                            normal[1],
                            normal[2]
                        )
                    })
                    .collect();
                detail!(
                    "part {label} geom {geometry_index}: {:?} clip {alpha_clip}, {} tri, flags 0x{:X}, shader {:?}, double_sided {}, game effects {game:?}, bbox {low:?}..{high:?}, textures {:?}, {} normal families: {flat:?}",
                    stage,
                    part.triangles.len() / 3,
                    part.flags,
                    part.shader_type,
                    part.double_sided,
                    part.static_textures,
                    families.len()
                );
            }
            // A sheet shows the pattern it names (its own UVs, not the plate
            // atlas); without one it would be a flat quad, so it is left out.
            let batch_material = if stage == Stage::Transparent {
                let pattern = pattern_texture(part)
                    .and_then(|name| sheet_material(&mut sheets, item, name, resolved, textures));
                match pattern {
                    Some(material) => material,
                    None => {
                        build.sheet_flat += part.triangles.len() / 3;
                        detail!(
                            "sheet without a pattern, skipped: {} triangles, textures {:?}",
                            part.triangles.len() / 3,
                            part.static_textures
                        );
                        continue;
                    }
                }
            } else {
                material.clone()
            };
            if stage == Stage::Transparent {
                build.sheet_drawn += part.triangles.len() / 3;
            }
            let index = open
                .iter()
                .position(|(known, _)| Arc::ptr_eq(known, &batch_material))
                .unwrap_or_else(|| {
                    open.push((batch_material.clone(), [None, None, None, None, None]));
                    open.len() - 1
                });
            let out =
                open[index].1[bucket_of(stage, alpha_clip, emissive)].get_or_insert_with(Vec::new);
            push_part(build, out, &mesh.vertices, part, stage, false);
        }
    }
    for (material, buckets) in open {
        let origin = material.origin.clone().unwrap_or(Origin::Plates);
        flush(
            build,
            buckets,
            material,
            label,
            geometry_index,
            origin,
            game.clone(),
        );
    }
}

/// Geometry without plates: each part names its own textures (gloves and
/// collar), drawn undyed, and parts naming none share the mesh's own atlas.
#[allow(clippy::too_many_arguments, reason = "the audit needs its provenance")]
fn push_plate_less(
    build: &mut Build,
    item: &LoadedItem,
    geometry: &ItemGeometry,
    geometry_index: usize,
    resolved: &Resolved,
    coop: &Coop,
    textures: &mut Textures,
    label: &str,
) {
    for mesh in &geometry.meshes {
        let mut cache = HashMap::new();
        let mut materials = Vec::with_capacity(mesh.parts.len());
        for part in &mesh.parts {
            materials.push(static_material(&mut cache, item, part, resolved, textures));
        }
        // The mesh's own atlas: its first part naming a diffuse texture,
        // which draws the parts naming none (palms, between fingers).
        let Some(shared) = materials.iter().flatten().next().cloned() else {
            continue;
        };
        // One batch per texture set, so parts sharing an atlas merge.
        let mut open: Vec<OpenPart> = Vec::new();
        for (part, material) in mesh.parts.iter().zip(&materials) {
            if !coop.draws(geometry.pattern, part) {
                build.coop_dropped += 1;
                continue;
            }
            if needs_effect_shader(part) {
                build.effect_dropped += part.triangles.len() / 3;
                continue;
            }
            let material = material.clone().unwrap_or_else(|| shared.clone());
            let (stage, alpha_clip, emissive) = stage_of(part);
            detail!(
                "plate-less part: {:?}, {} triangles, own textures {:?}",
                stage,
                part.triangles.len() / 3,
                part.static_textures
            );
            let index = open
                .iter()
                .position(|(known, _)| Arc::ptr_eq(known, &material))
                .unwrap_or_else(|| {
                    open.push((material.clone(), [None, None, None, None, None]));
                    open.len() - 1
                });
            let out =
                open[index].1[bucket_of(stage, alpha_clip, emissive)].get_or_insert_with(Vec::new);
            push_part(build, out, &mesh.vertices, part, stage, true);
        }
        for (material, buckets) in open {
            let origin = material.origin.clone().unwrap_or(Origin::Plates);
            flush(
                build,
                buckets,
                material,
                label,
                geometry_index,
                origin,
                None,
            );
        }
    }
}

/// The textures a plate-less part names: diffuse, normal, and metalness /
/// roughness / cavity in one map.
#[derive(PartialEq, Eq, Hash)]
struct Named(Option<String>, Option<String>, Option<String>);

/// The material of a plate-less part, `None` when it names no diffuse
/// texture: the mesh's own atlas draws it instead.
fn static_material(
    cache: &mut HashMap<Named, Option<Arc<Material>>>,
    item: &LoadedItem,
    part: &tgx::Part,
    resolved: &Resolved,
    textures: &mut Textures,
) -> Option<Arc<Material>> {
    let names =
        |suffixes: &[&str]| named_texture(&part.static_textures, suffixes).map(str::to_owned);
    let key = Named(
        names(&["_dif", "_diffuse"]),
        names(&["_norm", "_normal"]),
        names(&["_mrc"]),
    );
    if let Some(material) = cache.get(&key) {
        return material.clone();
    }
    let diffuse = key
        .0
        .as_deref()
        .and_then(|name| item_image(item, name, textures));
    let normal = key
        .1
        .as_deref()
        .and_then(|name| item_image(item, name, textures));
    let gearstack = key
        .2
        .as_deref()
        .and_then(|name| item_image(item, name, textures));
    let material = diffuse.map(|diffuse| {
        Arc::new(Material {
            diffuse: Some(diffuse),
            normal,
            gearstack,
            dyeslot: None,
            details: resolved.details.clone(),
            layers: resolved.layers,
            dyes: resolved.dyes.clone(),
            undyed: true,
            origin: Some(Origin::Named(part.static_textures.clone())),
        })
    });
    cache.insert(key, material.clone());
    material
}

/// The pattern a sheet shows: the diffuse-like texture it names, or its
/// first named texture.
fn pattern_texture(part: &tgx::Part) -> Option<&str> {
    named_texture(&part.static_textures, &["_dif", "_diffuse"])
        .or_else(|| part.static_textures.first().map(String::as_str))
}

/// The material of a glyph sheet: the pattern it names draws it, undyed by
/// any plate, with no gearstack so the shader takes the pattern's own alpha.
fn sheet_material(
    sheets: &mut HashMap<String, Arc<Material>>,
    item: &LoadedItem,
    name: &str,
    resolved: &Resolved,
    textures: &mut Textures,
) -> Option<Arc<Material>> {
    if let Some(material) = sheets.get(name) {
        return Some(material.clone());
    }
    let diffuse = item_image(item, name, textures)?;
    let material = Arc::new(Material {
        diffuse: Some(diffuse),
        normal: None,
        gearstack: None,
        dyeslot: None,
        details: resolved.details.clone(),
        layers: resolved.layers,
        dyes: resolved.dyes.clone(),
        undyed: false,
        origin: None,
    });
    sheets.insert(name.to_owned(), material.clone());
    Some(material)
}

/// Picks a part's texture among the ones it names: detail textures, tiled
/// over the base, are left out.
fn named_texture<'a>(names: &'a [String], suffixes: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find(|name| {
            !name.contains("detail") && suffixes.iter().any(|suffix| name.ends_with(suffix))
        })
        .map(String::as_str)
}

/// Appends a part's triangles to `out`, counting them; the plates, not the
/// glows or the plate-less parts, frame the camera.
fn push_part(
    build: &mut Build,
    out: &mut Vec<Vertex>,
    vertices: &tgx::Vertices,
    part: &tgx::Part,
    stage: Stage,
    plate_less: bool,
) {
    for tri in part.triangles.as_chunks::<3>().0 {
        for &index in tri {
            let i = index as usize;
            let position = vertices.positions.get(i).copied().unwrap_or([0.0; 3]);
            let normal = vertices.normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
            let tangent = vertices
                .tangents
                .get(i)
                .copied()
                .unwrap_or([1.0, 0.0, 0.0, 1.0]);
            let uv = vertices.uv0.get(i).copied().unwrap_or([0.0, 0.0]);
            let uv2 = vertices.uv2.get(i).copied().unwrap_or([0.0, 0.0]);
            let slot = f32::from(vertices.dye_slots.get(i).copied().unwrap_or(0));
            let skin = vertices.skin.get(i).copied().unwrap_or_default();
            if skin.weights.iter().sum::<f32>() <= 0.0 {
                build.zero_weight += 1;
            }
            if stage == Stage::Opaque && !plate_less {
                for axis in 0..3 {
                    build.min[axis] = build.min[axis].min(position[axis]);
                    build.max[axis] = build.max[axis].max(position[axis]);
                }
            }
            out.push(Vertex {
                position,
                normal,
                tangent,
                uv,
                uv2,
                slot,
                bones: skin.bones,
                weights: skin.weights,
            });
        }
        build.counts[match stage {
            Stage::Opaque => 0,
            Stage::Decal => 1,
            Stage::Transparent => 2,
        }] += 1;
        if plate_less {
            build.counts[3] += 1;
        }
    }
}

/// Pushes one material's non-empty buckets as batches.
fn flush(
    build: &mut Build,
    open: [Option<Vec<Vertex>>; 5],
    material: Arc<Material>,
    item: &str,
    geometry: usize,
    origin: Origin,
    game: Option<GameEffect>,
) {
    for (bucket, vertices) in open.into_iter().enumerate() {
        if let Some(vertices) = vertices
            && !vertices.is_empty()
        {
            let (stage, alpha_clip, emissive) = bucket_parts(bucket);
            build.batches.push(Batch {
                weapon: false,
                game: game.clone(),
                vertices,
                material: material.clone(),
                stage,
                alpha_clip,
                emissive,
                item: item.to_owned(),
                geometry,
                origin: origin.clone(),
            });
        }
    }
}
