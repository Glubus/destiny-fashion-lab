//! The weapon and the animation clip: loaded after the armor, mounted by the
//! renderer.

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
use crate::item::{Scene, Worn};
use crate::item::load::coop::{Coop};
use crate::item::load::entry::{parse_item};
use crate::item::load::{DYE_ANIMATIONS, load};
use crate::item::load::resolve::{resolve};
use crate::item::push::{Build};
use crate::item::push::plated::{push_item};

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
    store::block_on(async move {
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
    let (name, icon, shader_icon, weapon, shader) = store::block_on(async move {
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
