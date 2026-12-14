//! The outfit as the API stores it (format v1), and the editor's reactive
//! copy of it. The wire types mirror `server::models::outfits`; a server test
//! checks both read each other's JSON.

mod editor;
mod model;
mod panel;

pub use self::{
    editor::{ActiveEditor, Editor},
    model::{
        Body, Class, DEFAULT_WEAPON, Kind, Label, Payload, Piece, SharedOutfit, Slot, SlotPick,
        WeaponPick, WeaponPiece,
    },
    panel::{PanelTab, PickerTarget},
};
