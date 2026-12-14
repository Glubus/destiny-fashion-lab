//! The items table: what an item is, how a row is written and read.

mod kind;
mod look;
mod query;
mod store;

pub use entities::items::{ActiveModel, Column, Entity, Model};
pub use kind::{Kind, Slot};
pub(crate) use look::has_render_data;
pub use look::look_key;
pub use query::{Filter, ModelExt, Summary};
pub use store::Entry;

pub use crate::manifest::placement::Placement;

pub type Items = Entity;
