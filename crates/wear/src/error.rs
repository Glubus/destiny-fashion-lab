//! Why a wear could not be planned.

use dfl_types::guardian::Class;

/// Why a wear could not be planned.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The character is not on the account.
    #[error("no such character on the account")]
    NoCharacter,
    /// The outfit is for another class than the character's.
    #[error("this outfit is for {}, not for this character", .outfit.as_str())]
    WrongClass {
        outfit: Class,
        /// The class of the character, when Bungie reports one.
        character: Option<Class>,
    },
    #[error(transparent)]
    Bungie(#[from] bungie::Error),
    #[error("the catalog failed")]
    Catalog(#[from] catalog::Error),
}
