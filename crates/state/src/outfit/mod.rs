//! The editor's reactive copy of the outfit. The outfit as the API stores it
//! (format v1) is `dfl_types::outfit`, re-exported here: the wire types
//! mirror `server::models::outfits`, and a server test checks both read each
//! other's JSON.

mod editor;
mod panel;

pub use self::{
    editor::{ActiveEditor, Editor},
    panel::{PanelTab, PickerTarget},
};
pub use dfl_types::outfit::{
    Body, Class, DEFAULT_WEAPON, Kind, Label, Payload, Piece, SharedOutfit, Slot, SlotPick,
    WeaponPick, WeaponPiece,
};
