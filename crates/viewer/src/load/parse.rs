//! Parses an item's downloaded files: the gear file, the geometry
//! containers, and the textures they use.

use std::collections::{HashMap, HashSet};

use tgx::{Body, Container, DecodeOptions, Game, Gear, Mesh, Part, RenderMetadata, TexturePlate};

use super::image::Image;
use super::{CatalogItem, ItemGeometry, LoadedItem, Plates, SHADER_HOLOGRAM, STAGE_TRANSPARENTS};
use crate::Error;

/// Art arrangement used for armor, whose gear files have one class-agnostic set.
const ANY_CLASS: u32 = 0;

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
fn is_hologram(part: &Part) -> bool {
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
pub(super) fn encoded_files(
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
pub(super) fn decode_images(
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

/// An item's gear file and geometries, before its textures are decoded.
pub(super) struct Parsed {
    game: Game,
    gear: Gear,
    patterns: Vec<u32>,
    geometries: Vec<DecodedGeometry>,
}

impl Parsed {
    pub(super) fn new(
        body: Body,
        game: Game,
        gear: &[u8],
        geometry: &[Vec<u8>],
    ) -> Result<Self, Error> {
        let gear = Gear::from_json(gear, game)?;
        let options = DecodeOptions {
            game,
            ..DecodeOptions::default()
        };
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
                meshes: tgx::decode_geometry(&container, &metadata, &options)?,
                plates: metadata.texture_plates.into_iter().next(),
            });
        }
        let patterns = gear.patterns(body, ANY_CLASS).map(|p| p.hash).collect();
        Ok(Self {
            game,
            gear,
            patterns,
            geometries,
        })
    }

    /// The names of the textures the parts of plated geometries name that
    /// are not among `used`: kept encoded for the game's own materials.
    pub(super) fn kept_textures(&self, used: &HashSet<&str>) -> HashSet<&str> {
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
    pub(super) fn used_textures(&self) -> HashSet<&str> {
        self.geometries
            .iter()
            .flat_map(DecodedGeometry::texture_names)
            .chain(dye_texture_names(&self.gear))
            .collect()
    }

    /// Composes the plates from `images`, the decoded used textures.
    pub(super) fn finish(
        self,
        item: &CatalogItem,
        images: HashMap<String, Image>,
        encoded: HashMap<String, Vec<u8>>,
    ) -> LoadedItem {
        let game = self.game;
        let geometries = self
            .geometries
            .into_iter()
            .map(|geometry| ItemGeometry {
                pattern: geometry.pattern,
                plates: geometry
                    .plates
                    .map(|plate_set| Plates::compose(&plate_set, &images, game)),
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

#[cfg(test)]
mod tests {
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
