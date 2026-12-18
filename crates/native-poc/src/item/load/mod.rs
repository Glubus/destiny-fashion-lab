//! The armor set: catalog picks, downloads, and the batches the set adds up to.

pub(crate) mod coop;
mod entry;
pub(crate) mod resolve;
mod weapon;

pub(crate) use entry::parse_item;
pub use weapon::{load_animation, load_weapon};

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::sync::Arc;
use std::time::Instant;

use futures_util::future::join_all;
use tgx::{
    Clip, CoopTable, DyeAnimations, DyeLayer, DyeSource, EffectTable, Layer, MaterialProperties,
    PartKey, Skeleton, resolve_dyes,
};
use viewer::{Body, CatalogItem, Image, ItemGeometry, LoadedItem, Plates};

use crate::log::{detail, say};
use crate::store;
use crate::item::{SLOTS, Scene, Worn};
use crate::item::load::coop::{Coop};
use crate::item::load::entry::CatalogPage;
use crate::item::load::resolve::{resolve};
use crate::item::push::{Build};
use crate::item::push::plated::{push_item};

/// The cross-item rules, the animated dyes and the iridescence lookup, as the
/// web viewer reads them from `game-assets`.
const COOP: &[u8] = include_bytes!("../../../../../game-assets/coop.bin");
const DYE_ANIMATIONS: &[u8] = include_bytes!("../../../../../game-assets/dye-animations.bin");
const IRIDESCENCE: &[u8] = include_bytes!("../../../../../game-assets/iridescence-lookup.png");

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
    let started = Instant::now();

    let (armor, shader, animation) = store::block_on(async move {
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
                &net.text(&format!("{origin}/api/items/{shader_hash}"))
                    .await?,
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

/// Rows of an iridescence lookup (128 rows, one per id) that hold data: a
/// row with pure magenta in it is filler for an id nobody knows.
pub(crate) fn known_rows(image: &Image) -> [u32; 4] {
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
