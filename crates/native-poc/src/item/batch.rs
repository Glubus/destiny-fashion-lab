//! Parts to batches: the queue a part is drawn in and how its triangles
//! are bucketed and flushed.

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
use super::{Batch, GameEffect, Material, Origin, Stage, Vertex};
use super::resolve::{Build};

pub(super) const ALPHA_CLIP_FLAG: u32 = 0x8;
pub(super) const STAGE_DECALS: u8 = 1;
pub(super) const STAGE_TRANSPARENTS: u8 = 7;
pub(super) const SHADER_HOLOGRAM: i32 = 2;

/// Whether the part's shading is one of the game's effect programs
/// (`effects.bin`, `shader_type`), which this POC does not port. Those are
/// the god-ray cards: drawn with the gear material they are opaque sheets
/// (the Warlock's shoulder), so they are skipped until the effect path is
/// ported (see `GAPS.md`).
pub(super) fn needs_effect_shader(part: &tgx::Part) -> bool {
    part.render_stages.contains(&STAGE_TRANSPARENTS)
        && part.shader_type.is_some_and(|kind| kind != SHADER_HOLOGRAM)
}

/// Which queue the part is drawn in, whether its texels cut out below half
/// alpha, and whether it is an unlit glow card: stage 7 cards add their
/// emissive colour, the alpha-clipped hologram sheets blend, stage 1 decals
/// blend over their plate, everything else is opaque with the alpha clip the
/// part carries.
pub(super) fn stage_of(part: &tgx::Part) -> (Stage, bool, bool) {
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
pub(super) fn bucket_of(stage: Stage, alpha_clip: bool, emissive: bool) -> usize {
    match (stage, alpha_clip, emissive) {
        (Stage::Opaque, false, _) => 0,
        (Stage::Opaque, true, _) => 1,
        (Stage::Decal, _, _) => 2,
        (Stage::Transparent, _, false) => 3,
        (Stage::Transparent, _, true) => 4,
    }
}

pub(super) fn bucket_parts(bucket: usize) -> (Stage, bool, bool) {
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

/// Appends a part's triangles to `out`, counting them; the plates, not the
/// glows or the plate-less parts, frame the camera.
pub(super) fn push_part(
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
pub(super) fn flush(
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


