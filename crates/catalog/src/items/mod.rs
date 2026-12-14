//! The items table: what an item is, how a row is written and read.

mod color;
mod kind;
mod look;
mod palette;
mod query;
mod store;

pub use color::dominant as dominant_color;
pub use entities::items::{ActiveModel, Column, Entity, Model};
pub use kind::{Kind, Slot};
pub(crate) use look::has_render_data;
pub use look::look_key;
pub use palette::{ShaderColors, shader_colors};
pub use query::{Filter, ModelExt, Summary, UncoloredShader};
pub use store::Entry;

pub type Items = Entity;
