//! Outfits the tests of this module share.

use crate::core::outfit::Payload;

/// Parses `json` as an outfit.
pub(super) fn outfit(json: &str) -> Payload {
    serde_json::from_str(json).expect("valid payload")
}

pub(super) const BASE: &str =
    r#"{"v":1,"class":"titan","body":"female","slots":{"helmet":{"item":1,"shader":9}}}"#;

/// The outfits of a page: the same look but for the weapon.
pub(super) fn outfits(count: u32) -> Vec<Payload> {
    (1..=count)
        .map(|weapon| {
            outfit(&format!(
                r#"{{"v":1,"class":"titan","body":"female","slots":{{"helmet":{{"item":1}}}},"weapon":{{"item":{weapon}}}}}"#
            ))
        })
        .collect()
}
