//! What the signed-in account owns: `GET /api/me/owned`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    pub status: Status,
    /// Catalog hashes the account can use, every hash sharing a look
    /// included.
    #[serde(default)]
    pub hashes: Vec<u32>,
}

/// Whether Bungie let the inventory be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ready,
    /// The Bungie application lacks the scope to read the inventories.
    NeedsInventoryScope,
    Unavailable,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_server_answers() {
        let ready: Inventory =
            serde_json::from_str(r#"{"status":"ready","hashes":[1,2]}"#).expect("ready");
        assert_eq!((ready.status, ready.hashes.len()), (Status::Ready, 2));
        let withheld: Inventory =
            serde_json::from_str(r#"{"status":"needs_inventory_scope","hashes":[]}"#)
                .expect("withheld");
        assert_eq!(withheld.status, Status::NeedsInventoryScope);
    }
}
