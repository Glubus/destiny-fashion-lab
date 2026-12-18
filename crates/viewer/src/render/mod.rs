//! GPU side: the gear geometry and materials for three-d, and the scene
//! holding the five armor slots. Port of `TGXMLoader.makeGeometries`,
//! `makeModel` / `selectMaterial` (armor parts) and the D2 gear materials.

mod camera;
mod capture;
pub(crate) mod dye;
pub(crate) mod fallbacks;
mod geometry;
mod material;
mod named;
mod plates;
mod scene;
mod shading;
mod upload;

pub use camera::ViewShift;
pub use material::take_shader_error;
pub use scene::{SLOTS, Scene};
