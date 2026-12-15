//! Loads a full armor set and a shader with the existing `viewer` CDN client
//! and TGX decoder, resolves the dye layers the way the web viewer does
//! (`tgx::resolve_dyes`), and turns every part into a textured batch for the
//! wgpu renderer.

use std::error::Error;
use std::rc::Rc;
use std::time::Instant;

use futures_util::future::join_all;
use tgx::{DyeLayer, DyeSource, Layer, resolve_dyes};
use viewer::{Body, CatalogItem, Cdn, Image, LoadedItem};

pub const ORIGIN: &str = "https://d2fl.prism.am";
/// "3 Connections": blue, pink and gray, custom dyes.
pub const DEFAULT_SHADER: u32 = 3554810766;
pub const DEFAULT_CLASS: &str = "titan";
pub const SLOTS: [&str; 5] = ["helmet", "arms", "chest", "legs", "class_item"];

const ALPHA_CLIP_FLAG: u32 = 0x8;
const STAGE_DECALS: u8 = 1;
const STAGE_TRANSPARENTS: u8 = 7;
const SHADER_HOLOGRAM: i32 = 2;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 4],
    pub uv: [f32; 2],
    pub uv2: [f32; 2],
    pub slot: f32,
}

#[derive(Clone)]
pub struct Detail {
    pub diffuse: Option<Rc<Image>>,
    pub normal: Option<Rc<Image>>,
}

/// Textures and dye layers shared by the batches of one geometry.
pub struct Material {
    pub diffuse: Option<Rc<Image>>,
    pub normal: Option<Rc<Image>>,
    pub gearstack: Option<Rc<Image>>,
    pub dyeslot: Option<Rc<Image>>,
    /// Armor, cloth, suit detail textures.
    pub details: [Detail; 3],
    /// Six dye layers: primary and secondary of each armor channel.
    pub layers: [DyeLayer; 6],
}

pub struct Batch {
    pub vertices: Vec<Vertex>,
    pub material: Rc<Material>,
    pub alpha_clip: bool,
}

pub struct Scene {
    pub name: String,
    pub batches: Vec<Batch>,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

fn runtime() -> Result<tokio::runtime::Runtime, Box<dyn Error>> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?)
}

/// The API sends the catalog entry plus `name` and presentation fields; the
/// catalog item is parsed from the same value (flattening breaks string map
/// keys like `dye_slots`).
fn parse_item(body: &str) -> Result<(String, CatalogItem), serde_json::Error> {
    let value: serde_json::Value = serde_json::from_str(body)?;
    let name = value
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Ok((name, serde_json::from_value(value)?))
}

#[derive(serde::Deserialize)]
struct CatalogPage {
    items: Vec<CatalogEntry>,
}

#[derive(serde::Deserialize)]
struct CatalogEntry {
    hash: u32,
}

async fn get_text(client: &reqwest::Client, url: &str) -> Result<String, Box<dyn Error>> {
    Ok(client
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?)
}

/// Downloads and decodes the armor set of `class` plus `shader_hash` (`0`
/// for no shader). `origin` is the site serving the catalog API and the
/// `/cdn` bundle endpoint.
pub fn load(class: &str, shader_hash: u32, origin: &str) -> Result<Scene, Box<dyn Error>> {
    let origin = origin.trim_end_matches('/');
    let rt = runtime()?;
    let started = Instant::now();

    let (armor, shader) = rt.block_on(async move {
        let client = reqwest::Client::new();
        let mut armor = Vec::new();
        for slot in SLOTS {
            let url = format!(
                "{origin}/api/catalog?kind=armor&class={class}&slot={slot}&page_size=1&exotic=false"
            );
            let page: CatalogPage = serde_json::from_str(&get_text(&client, &url).await?)?;
            let hash = page.items[0].hash;
            let item =
                parse_item(&get_text(&client, &format!("{origin}/api/items/{hash}")).await?)?;
            armor.push(item);
        }
        let shader = if shader_hash == 0 {
            None
        } else {
            Some(parse_item(
                &get_text(&client, &format!("{origin}/api/items/{shader_hash}")).await?,
            )?)
        };
        let cdn = Cdn::server(&format!("{origin}/cdn"));
        let armors = join_all(armor.iter().map(|(name, item)| {
            let cdn = cdn.clone();
            let name = name.clone();
            async move {
                let loaded = cdn.load(item, Body::Male).await?;
                Ok::<_, viewer::Error>((name, loaded))
            }
        }));
        let shader_future = async {
            match &shader {
                Some((name, item)) => {
                    let loaded = cdn.load(item, Body::Male).await?;
                    Ok::<_, viewer::Error>(Some((name.clone(), loaded)))
                }
                None => Ok(None),
            }
        };
        let (armor_results, shader) = futures_util::future::join(armors, shader_future).await;
        let armor = armor_results.into_iter().collect::<Result<Vec<_>, _>>()?;
        let shader = shader?;
        Ok::<_, Box<dyn Error>>((armor, shader))
    })?;
    let loaded_in = started.elapsed();

    let shader_item = shader.as_ref().map(|(_, loaded)| loaded);
    let shader_name = shader
        .as_ref()
        .map_or_else(|| "no shader".to_owned(), |(name, _)| name.clone());

    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let mut batches = Vec::new();
    let mut triangles = 0usize;
    let mut labels = Vec::new();
    for (label, loaded) in &armor {
        let resolved = resolve(loaded, shader_item);
        push_item(
            &mut batches,
            loaded,
            &resolved,
            &mut min,
            &mut max,
            &mut triangles,
        );
        labels.push(label.clone());
    }
    if !min[0].is_finite() {
        min = [-0.5, -0.5, -0.5];
        max = [0.5, 0.5, 0.5];
    }

    eprintln!(
        "{} + {shader_name}: load {loaded_in:?}, {triangles} triangles, {} batches",
        labels.join(", "),
        batches.len()
    );
    Ok(Scene {
        name: format!("{class} set — {shader_name}"),
        batches,
        min,
        max,
    })
}

struct Resolved {
    layers: [DyeLayer; 6],
    details: [Detail; 3],
}

/// The shader's textures first, then the item's; images kept encoded are
/// decoded on demand.
fn lookup_image(shader: Option<&LoadedItem>, item: &LoadedItem, name: &str) -> Option<Rc<Image>> {
    let owner = shader.unwrap_or(item);
    let find = |loaded: &LoadedItem| {
        loaded
            .images
            .get(name)
            .cloned()
            .or_else(|| loaded.image(name).map(|image| image.into_owned()))
    };
    find(owner).or_else(|| find(item)).map(Rc::new)
}

fn resolve(item: &LoadedItem, shader: Option<&LoadedItem>) -> Resolved {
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
            .and_then(|name| lookup_image(shader, item, name));
        let normal = dye
            .and_then(|d| d.textures.normal.as_ref())
            .map(|texture| texture.name.as_str())
            .and_then(|name| lookup_image(shader, item, name));
        Detail { diffuse, normal }
    });
    Resolved { layers, details }
}

/// Main opaque shading only: transparent glows, decals and hologram sheets
/// stay out of this POC.
fn main_shading(part: &tgx::Part) -> Option<bool> {
    let alpha_clip = part.flags & ALPHA_CLIP_FLAG != 0;
    if part.render_stages.contains(&STAGE_TRANSPARENTS)
        || part.render_stages.contains(&STAGE_DECALS)
    {
        return None;
    }
    if alpha_clip && part.shader_type == Some(SHADER_HOLOGRAM) {
        return None;
    }
    Some(alpha_clip)
}

fn push_item(
    batches: &mut Vec<Batch>,
    item: &LoadedItem,
    resolved: &Resolved,
    min: &mut [f32; 3],
    max: &mut [f32; 3],
    triangles: &mut usize,
) {
    for geometry in &item.geometries {
        let Some(plates) = &geometry.plates else {
            continue;
        };
        let material = Rc::new(Material {
            diffuse: plates.diffuse.clone().map(Rc::new),
            normal: plates.normal.clone().map(Rc::new),
            gearstack: plates.gearstack.clone().map(Rc::new),
            dyeslot: plates.dyeslot.clone().map(Rc::new),
            details: [
                resolved.details[0].clone(),
                resolved.details[1].clone(),
                resolved.details[2].clone(),
            ],
            layers: resolved.layers,
        });
        let mut open: [Option<Vec<Vertex>>; 2] = [None, None];
        for mesh in &geometry.meshes {
            let vertices = &mesh.vertices;
            for part in &mesh.parts {
                let Some(alpha_clip) = main_shading(part) else {
                    continue;
                };
                let out = open[usize::from(alpha_clip)].get_or_insert_with(Vec::new);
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
                        for axis in 0..3 {
                            min[axis] = min[axis].min(position[axis]);
                            max[axis] = max[axis].max(position[axis]);
                        }
                        out.push(Vertex {
                            position,
                            normal,
                            tangent,
                            uv,
                            uv2,
                            slot,
                        });
                    }
                    *triangles += 1;
                }
            }
        }
        for (flag, vertices) in open.into_iter().enumerate() {
            if let Some(vertices) = vertices
                && !vertices.is_empty()
            {
                batches.push(Batch {
                    vertices,
                    material: material.clone(),
                    alpha_clip: flag == 1,
                });
            }
        }
    }
}
