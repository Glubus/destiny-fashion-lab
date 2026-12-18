//! Geometry with plates: every part draws from the geometry's plate atlas.

use std::collections::{HashMap, HashSet};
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
use crate::item::{GameEffect, Material, OpenPart, Origin, Stage};
use crate::item::load::coop::{Coop};
use crate::item::load::resolve::{Resolved, Textures, item_image};
use crate::item::push::{Build, bucket_of, flush, needs_effect_shader, push_part, stage_of};
use crate::item::push::plate_less::{pattern_texture, push_plate_less, sheet_material};

#[expect(
    clippy::too_many_arguments,
    reason = "a part's carriers: the build, the resolved material set and the tables"
)]
pub(crate) fn push_item(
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
pub(crate) fn push_plated(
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
