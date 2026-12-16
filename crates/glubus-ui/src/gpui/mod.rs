//! GlubusUI for GPUI (feature `gpui`): the components a native shell calls, drawn from the same sheets as the Leptos ones.
//!
//! A component's GPUI side lives in its own folder, beside the Leptos one: `<kind>/<component>/gpui.rs`, next to `mod.rs` and its `.css`. The values it draws
//! with come from [`tokens`], which the build reads out of those `.css` files, so a change to a sheet reaches both. Shared choices (`ActionKind`, …) are
//! the Leptos component's own types.
//!
//! An interactive component is a struct (`RenderOnce`) with its handlers; a surface with no behaviour of its own is a function returning a styled `Div` the
//! caller fills.

pub mod tokens;

pub use crate::actions::action_button::ActionKind;
pub use crate::actions::action_button::gpui::ActionButton;
pub use crate::cards::item_tile::gpui::ItemTile;
pub use crate::cards::slot_card::gpui::{SlotCard, SlotLine};
pub use crate::identity::brand::gpui::brand;
pub use crate::layout::collapsible_column::gpui::ColumnHead;
pub use crate::layout::header::gpui::header_link;
pub use crate::layout::side_panel::gpui::side_panel;
pub use crate::navigation::segmented::gpui::Segmented;
pub use crate::navigation::switch::gpui::Switch;

/// A press handler, as GPUI's `on_click` takes it.
pub(crate) type ClickHandler = Box<dyn Fn(&::gpui::ClickEvent, &mut ::gpui::Window, &mut ::gpui::App)>;
