//! The sockets of an item instance (component 305).

use crate::prelude::*;

#[derive(Debug, Default, Deserialize)]
pub(super) struct Sockets {
    #[serde(default)]
    pub(super) sockets: Vec<Socket>,
}

/// One socket of an item (component 305): the plug it holds.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Socket {
    pub plug_hash: Option<u32>,
    #[serde(default = "enabled")]
    pub is_enabled: bool,
}

const fn enabled() -> bool {
    true
}
