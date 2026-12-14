//! The envelope of a profile component and why one can be withheld.

use std::collections::HashMap;

use super::socket::Sockets;

use crate::prelude::*;

/// A component of the profile. Bungie keeps the private ones (inventories,
/// vault, loadouts) from an application whose OAuth scopes do not include
/// them: the component is there, without `data`.
#[derive(Debug, Deserialize)]
pub(super) struct Component<T> {
    pub(super) data: Option<T>,
    /// Bungie switched the component off.
    #[serde(default)]
    pub(super) disabled: bool,
}

/// Why a private component of the profile cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Withheld {
    /// Bungie sent the component without its data: the application lacks
    /// the scope "Read your Destiny 2 vault and inventory".
    MissingScope,
    /// Bungie reports the component as disabled (maintenance).
    Disabled,
}

impl<T> Component<T> {
    pub(super) fn read(this: Option<&Self>) -> Result<&T, Withheld> {
        match this {
            Some(Self {
                data: Some(data), ..
            }) => Ok(data),
            Some(Self { disabled: true, .. }) => Err(Withheld::Disabled),
            _ => Err(Withheld::MissingScope),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct ItemComponents {
    pub(super) sockets: Option<Component<HashMap<String, Sockets>>>,
}
