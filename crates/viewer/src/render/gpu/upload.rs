//! Builds the GPU objects of an item: its parts, their geometry and
//! materials.

use std::{collections::HashMap, rc::Rc};

use tgx::{DyeSource, EffectStage, EffectTable, Mesh, Part, PartKey, resolve_dyes};
use three_d::{Context, Gm, Texture2D, Texture2DArray};

use super::geometry::{MeshBuffers, PartGeometry, Placement};
use crate::load::{ItemGeometry, LoadedItem, Plates};
use crate::render::effects::ssao::SharedOcclusion;
use crate::render::materials::game::{GameInputs, GameMaterial};
use crate::render::materials::gear::{GearMaterial, PartMaterial};
use crate::render::materials::shading::Shading;
use crate::render::textures::dye::{DyeSet, dye_set};
use crate::render::textures::fallbacks::Fallbacks;
use crate::render::textures::named::{
    Patterns, is_distortion, named_upload, part_patterns, static_textures,
};
use crate::render::textures::plates::{PlateTextures, plate_array, plate_textures};

pub(crate) type GpuPart = Gm<PartGeometry, PartMaterial>;

/// Textures of the items' files uploaded so far, by name.
type NamedTextures = HashMap<String, Rc<Texture2D>>;

/// What the uploads of one scene share.
#[derive(Clone, Copy)]
pub(crate) struct Upload<'a> {
    pub(crate) context: &'a Context,
    pub(crate) fallbacks: &'a Fallbacks,
    pub(crate) occlusion: &'a SharedOcclusion,
    pub(crate) placement: &'a Placement,
}

impl Upload<'_> {
    fn geometry(&self, buffers: &Rc<MeshBuffers>, pattern: u32, part: &Part) -> PartGeometry {
        PartGeometry::new(
            self.context,
            buffers,
            part,
            self.placement,
            part_key(pattern, part),
        )
    }

    fn material(
        &self,
        shading: Shading,
        plates: Rc<PlateTextures>,
        dyes: &Rc<DyeSet>,
        patterns: Patterns,
        part: &Part,
    ) -> GearMaterial {
        GearMaterial {
            shading,
            iridescence: self.fallbacks.iridescence.clone(),
            clock: self.fallbacks.clock.clone(),
            glyphs: patterns.glyphs,
            glow_mask: patterns.glow_mask,
            glow_override: patterns.glow_override,
            plates,
            dyes: dyes.clone(),
            occlusion: self.occlusion.clone(),
            double_sided: part.double_sided,
        }
    }
}

/// Builds the GPU objects of an item, dyed by `shader` (the item's own
/// dyes without one).
pub(crate) fn upload(
    upload: &Upload<'_>,
    item: &LoadedItem,
    shader: Option<&LoadedItem>,
) -> Vec<GpuPart> {
    let Upload {
        context, fallbacks, ..
    } = *upload;
    fn source(loaded: &LoadedItem) -> DyeSource<'_> {
        DyeSource {
            gear: &loaded.gear,
            channels: &loaded.dye_slots,
        }
    }
    let table = fallbacks.game.table();
    let effects = item
        .geometries
        .iter()
        .any(|geometry| has_effects(&table, geometry))
        .then_some(&*table);
    // The game's materials take the dyes of the shader when there is one.
    let item_dyes = Rc::new(dye_set(
        context,
        fallbacks,
        item,
        resolve_dyes(source(item), None),
        item,
        effects.filter(|_| shader.is_none()),
    ));
    let shader_dyes = match shader {
        Some(shader) => Rc::new(dye_set(
            context,
            fallbacks,
            item,
            resolve_dyes(source(item), Some(source(shader))),
            shader,
            effects,
        )),
        None => item_dyes.clone(),
    };

    let upload = ItemUpload {
        upload: *upload,
        item,
        table: &table,
        item_dyes,
        shader_dyes,
    };
    let mut parts = Vec::new();
    let mut named = NamedTextures::new();
    for geometry in &item.geometries {
        match &geometry.plates {
            Some(plates) => upload.plated(geometry, plates, &mut named, &mut parts),
            None => upload.plate_less(geometry, &mut named, &mut parts),
        }
    }
    parts
}

/// Whether the game has materials for a part of `geometry`: of the plated
/// geometries only, the others having no plates to bind.
fn has_effects(table: &EffectTable, geometry: &ItemGeometry) -> bool {
    geometry.plates.is_some()
        && geometry.meshes.iter().any(|mesh| {
            mesh.parts
                .iter()
                .any(|part| !table.effects(&part_key(geometry.pattern, part)).is_empty())
        })
}

/// One item being uploaded.
struct ItemUpload<'a> {
    upload: Upload<'a>,
    item: &'a LoadedItem,
    table: &'a EffectTable,
    /// The item's own dyes, for its plate-less parts.
    item_dyes: Rc<DyeSet>,
    /// The dyes the plated parts draw with: the shader's, if any.
    shader_dyes: Rc<DyeSet>,
}

impl ItemUpload<'_> {
    fn plated(
        &self,
        geometry: &ItemGeometry,
        plates: &Plates,
        named: &mut NamedTextures,
        parts: &mut Vec<GpuPart>,
    ) {
        let Upload {
            context, fallbacks, ..
        } = self.upload;
        let games = has_effects(self.table, geometry).then(|| GameSources {
            upload: self.upload,
            item: self.item,
            table: self.table,
            plates: Rc::new(plate_array(context, plates)),
            dyes: &self.shader_dyes,
        });
        let plates = Rc::new(plate_textures(context, fallbacks, plates));
        for mesh in &geometry.meshes {
            let materials = |part: &Part| {
                let patterns = part_patterns(context, fallbacks, part, self.item, named);
                let games = games.as_ref().map_or_else(Vec::new, |games| {
                    games.materials(geometry.pattern, part, named)
                });
                (patterns, games)
            };
            upload_mesh(
                &self.upload,
                geometry.pattern,
                mesh,
                &plates,
                &self.shader_dyes,
                materials,
                parts,
            );
        }
    }

    fn plate_less(
        &self,
        geometry: &ItemGeometry,
        named: &mut NamedTextures,
        parts: &mut Vec<GpuPart>,
    ) {
        let Upload {
            context, fallbacks, ..
        } = self.upload;
        for mesh in &geometry.meshes {
            let textures =
                |part: &Part| static_textures(context, fallbacks, part, self.item, named);
            upload_static_mesh(
                &self.upload,
                geometry.pattern,
                mesh,
                textures,
                &self.item_dyes,
                parts,
            );
        }
    }
}

/// What the game's own materials of a plated geometry are built from.
struct GameSources<'a> {
    upload: Upload<'a>,
    item: &'a LoadedItem,
    table: &'a EffectTable,
    plates: Rc<Texture2DArray>,
    dyes: &'a Rc<DyeSet>,
}

impl GameSources<'_> {
    /// The game's materials of `part` of the geometry drawn with `pattern`,
    /// one per pass it draws in.
    fn materials(&self, pattern: u32, part: &Part, named: &mut NamedTextures) -> Vec<GameMaterial> {
        let Upload {
            context,
            fallbacks,
            occlusion,
            ..
        } = self.upload;
        let textures = |count: usize, named: &mut NamedTextures| {
            part.static_textures
                .iter()
                .take(count)
                .map(|name| named_upload(context, self.item, named, name))
                .collect::<Vec<_>>()
        };
        self.table
            .effects(&part_key(pattern, part))
            .iter()
            .filter_map(|effect| {
                let inputs = GameInputs {
                    shared: &fallbacks.game,
                    plates: &self.plates,
                    dyes: self.dyes,
                    clock: &fallbacks.clock,
                    iridescence: &fallbacks.iridescence,
                    occlusion,
                    black: &fallbacks.black,
                    double_sided: part.double_sided,
                };
                let textures = textures(effect.textures.len(), &mut *named);
                GameMaterial::new(inputs, effect, &textures)
            })
            .collect()
    }
}

/// The cross-item key of `part`, drawn with pattern `pattern`.
const fn part_key(pattern: u32, part: &Part) -> PartKey {
    PartKey {
        pattern,
        start_index: part.start_index,
        index_count: part.index_count,
    }
}

fn upload_static_mesh(
    upload: &Upload<'_>,
    pattern: u32,
    mesh: &Mesh,
    mut textures: impl FnMut(&Part) -> Option<Rc<PlateTextures>>,
    dyes: &Rc<DyeSet>,
    parts: &mut Vec<GpuPart>,
) {
    let drawn: Vec<_> = mesh
        .parts
        .iter()
        .filter(|p| !p.triangles.is_empty())
        .map(|part| (part, textures(part)))
        .collect();
    // Parts naming no texture fill the gaps between the glove pieces
    // (palms, between fingers) and share the mesh's glove atlas.
    let Some(shared) = drawn.iter().find_map(|(_, textures)| textures.clone()) else {
        return;
    };
    let buffers = Rc::new(MeshBuffers::new(upload.context, &mesh.vertices));
    for (part, textures) in drawn {
        let material = upload.material(
            Shading::Static,
            textures.unwrap_or_else(|| shared.clone()),
            dyes,
            Patterns::plain(upload.fallbacks),
            part,
        );
        parts.push(Gm::new(
            upload.geometry(&buffers, pattern, part),
            PartMaterial::Gear(material),
        ));
    }
}

fn upload_mesh(
    upload: &Upload<'_>,
    pattern: u32,
    mesh: &Mesh,
    plates: &Rc<PlateTextures>,
    dyes: &Rc<DyeSet>,
    mut materials: impl FnMut(&Part) -> (Patterns, Vec<GameMaterial>),
    parts: &mut Vec<GpuPart>,
) {
    let buffers = Rc::new(MeshBuffers::new(upload.context, &mesh.vertices));
    for part in mesh.parts.iter().filter(|p| !p.triangles.is_empty()) {
        let shading = Shading::of(part);
        let (patterns, mut games) = materials(part);
        // A distortion card shows nothing as a plain glow: only the game's
        // own material of it draws.
        let distortion = is_distortion(part);
        if distortion && games.is_empty() {
            continue;
        }
        let geometry = || upload.geometry(&buffers, pattern, part);
        // The game's own material of the pass the part draws in replaces
        // the ported one; its other passes draw too.
        let stage = if matches!(shading, Shading::Emissive { .. }) {
            EffectStage::Transparent
        } else {
            EffectStage::Opaque
        };
        match games.iter().position(|game| game.stage() == stage) {
            Some(own) => parts.push(Gm::new(
                geometry(),
                PartMaterial::Game(games.swap_remove(own)),
            )),
            None if distortion => {}
            None => {
                let material = upload.material(shading, plates.clone(), dyes, patterns, part);
                parts.push(Gm::new(geometry(), PartMaterial::Gear(material)));
            }
        }
        for game in games {
            parts.push(Gm::new(geometry(), PartMaterial::Game(game)));
        }
    }
}
