//! Fixtures the tests of several modules share.

use bungie::{ItemDefinition, SocketEntry};
use serde_json::json;

/// The sockets of an armor piece as Bungie lists them: perks, the shader
/// at 4, the ornament at 10.
pub fn armor_definition(tier: i32) -> ItemDefinition {
    serde_json::from_value(json!({
        "classType": 0,
        "inventory": { "tierType": tier },
        "sockets": { "socketEntries": [
            { "socketTypeHash": 3_497_077_129_u32, "singleInitialItemHash": 2_805_134_531_u32,
              "reusablePlugSetHash": 1221 },
            { "socketTypeHash": 1, "singleInitialItemHash": 0 },
            { "socketTypeHash": 2 },
            { "socketTypeHash": 3, "singleInitialItemHash": 0 },
            { "socketTypeHash": 2_321_980_680_u32, "singleInitialItemHash": 4_248_210_736_u32,
              "reusablePlugSetHash": 236_342_179 },
            { "socketTypeHash": 5, "singleInitialItemHash": 320_680_844, "randomizedPlugSetHash": 7 },
            { "socketTypeHash": 6, "singleInitialItemHash": 0 },
            { "socketTypeHash": 7 },
            { "socketTypeHash": 8 },
            { "socketTypeHash": 9 },
            { "socketTypeHash": 3_615_823_056_u32, "singleInitialItemHash": 702_981_643,
              "reusablePlugSetHash": 1_300_390_005 },
            { "socketTypeHash": 1_489_351_422_u32, "singleInitialItemHash": 951_340_179 },
        ] },
    }))
    .expect("valid definition")
}

pub fn entries(definition: &ItemDefinition) -> &[SocketEntry] {
    &definition.sockets.socket_entries
}
