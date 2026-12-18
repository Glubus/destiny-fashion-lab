//! Loads a full armor set and a shader with the existing `viewer` CDN client
//! and TGX decoder, resolves the dye layers the way the web viewer does
//! (`tgx::resolve_dyes`), and turns every part into a textured batch for the
//! wgpu renderer.

mod batch;
mod entry;
mod load;
mod plate_less;
mod plated;
mod resolve;
mod weapon;

pub(crate) use entry::parse_item;
pub use load::load;
pub use weapon::{load_animation, load_weapon};

use std::collections::{HashMap, HashSet};

use std::sync::Arc;

use tgx::{Clip, DyeAnimations, DyeLayer, EffectTable, Layer, MaterialProperties, Skeleton};
use viewer::{Image, ItemGeometry, Plates};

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
