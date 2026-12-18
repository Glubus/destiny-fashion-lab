//! Geometry without plates: parts that name their own textures.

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
use crate::item::{Material, OpenPart, Origin};
use crate::item::load::coop::{Coop};
use crate::item::load::resolve::{Resolved, Textures, item_image};
use crate::item::push::{Build, bucket_of, flush, needs_effect_shader, push_part, stage_of};

/// Geometry without plates: each part names its own textures (gloves and
/// collar), drawn undyed, and parts naming none share the mesh's own atlas.
#[allow(clippy::too_many_arguments, reason = "the audit needs its provenance")]
pub(crate) fn push_plate_less(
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
pub(crate) struct Named(Option<String>, Option<String>, Option<String>);

/// The material of a plate-less part, `None` when it names no diffuse
/// texture: the mesh's own atlas draws it instead.
pub(crate) fn static_material(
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
pub(crate) fn pattern_texture(part: &tgx::Part) -> Option<&str> {
    named_texture(&part.static_textures, &["_dif", "_diffuse"])
        .or_else(|| part.static_textures.first().map(String::as_str))
}

/// The material of a glyph sheet: the pattern it names draws it, undyed by
/// any plate, with no gearstack so the shader takes the pattern's own alpha.
pub(crate) fn sheet_material(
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
pub(crate) fn named_texture<'a>(names: &'a [String], suffixes: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find(|name| {
            !name.contains("detail") && suffixes.iter().any(|suffix| name.ends_with(suffix))
        })
        .map(String::as_str)
}
