//! The dye layers and detail textures a part resolves to.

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
use crate::item::{Detail};

pub(crate) struct Resolved {
    pub(crate) layers: [DyeLayer; 6],
    pub(crate) details: [Detail; 3],
    pub(crate) dyes: [Option<(u32, MaterialProperties)>; 3],
}

/// One decoded image per `(item, name)` pair: every batch naming the same
/// dye detail texture shares the `Arc`, so the renderer uploads it once.
pub(crate) type Textures = HashMap<(usize, String), Arc<Image>>;

/// The item's own image `name`, decoded once and shared.
pub(crate) fn item_image(item: &LoadedItem, name: &str, textures: &mut Textures) -> Option<Arc<Image>> {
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
pub(crate) fn lookup_image(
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

pub(crate) fn resolve(item: &LoadedItem, shader: Option<&LoadedItem>, textures: &mut Textures) -> Resolved {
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
