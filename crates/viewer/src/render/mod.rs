//! GPU side: the gear geometry and materials for three-d, and the scene
//! holding the five armor slots. Port of `TGXMLoader.makeGeometries`,
//! `makeModel` / `selectMaterial` (armor parts) and the D2 gear materials.

mod camera;
mod capture;
mod effects;
mod gpu;
mod materials;
mod scene;
mod textures;

pub use camera::ViewShift;
pub use materials::gear::take_shader_error;
pub use scene::{SLOTS, Scene};
