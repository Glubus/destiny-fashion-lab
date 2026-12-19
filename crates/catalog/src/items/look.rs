use std::collections::BTreeSet;

use dfl_types::{cdn::Folders, game::Game, guardian::Class};

use crate::{
    items::{Kind, Slot},
    manifest::placement::Placement,
};

/// CDN paths of the gear files, meshes and texture containers of a gear
/// asset (`{gear: [..], content: [{geometry: [..], textures: [..]}]}`) of
/// `game`.
pub(super) fn asset_files(
    asset: &serde_json::Value,
    game: Game,
) -> impl Iterator<Item = String> + '_ {
    fn names(value: Option<&serde_json::Value>) -> impl Iterator<Item = &str> {
        value
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
    }
    let folders = Folders::of(game);
    let gear = names(asset.get("gear")).map(move |name| format!("{}{name}", folders.gear));
    let content = asset
        .get("content")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten();
    let parts = content.flat_map(move |content| {
        let meshes =
            names(content.get("geometry")).map(move |name| format!("{}{name}", folders.geometry));
        let textures =
            names(content.get("textures")).map(move |name| format!("{}{name}", folders.textures));
        meshes.chain(textures)
    });
    gear.chain(parts)
}

/// Armor, ornaments and weapons need geometry; shaders only need their gear file
/// (dyes), they have no mesh of their own.
pub(crate) fn has_render_data(kind: Kind, asset: &serde_json::Value) -> bool {
    let non_empty = |value: &serde_json::Value| value.as_array().is_some_and(|a| !a.is_empty());
    match kind {
        Kind::Shader => asset.get("gear").is_some_and(non_empty),
        Kind::Armor | Kind::Ornament | Kind::Weapon => asset
            .get("content")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|content| {
                content
                    .iter()
                    .any(|c| c.get("geometry").is_some_and(non_empty))
            }),
    }
}

/// Identifies what an item looks like: reissues and transmog copies of one
/// model share it. It is a digest of the kind, class, slot, name and the
/// sorted geometry files (the gear files for shaders, which have no mesh).
#[must_use]
pub fn look_key(placement: Placement, name: &str, asset: &serde_json::Value) -> String {
    use sha2::{Digest, Sha256};

    let mut files = BTreeSet::new();
    let names = |value: Option<&serde_json::Value>| {
        value
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    if placement.kind == Kind::Shader {
        files.extend(names(asset.get("gear")));
    } else {
        for content in asset
            .get("content")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
        {
            files.extend(names(content.get("geometry")));
        }
    }
    let mut digest = Sha256::new();
    for part in [
        placement.kind.as_str(),
        placement.class.map_or("", Class::as_str),
        placement.slot.map_or("", Slot::as_str),
        name,
    ] {
        digest.update(part.as_bytes());
        digest.update([0]);
    }
    for file in &files {
        digest.update(file.as_bytes());
        digest.update([0]);
    }
    hex::encode(&digest.finalize()[..16])
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn armor(name: &str, geometry: &[&str]) -> (Placement, String, serde_json::Value) {
        let placement = Placement {
            kind: Kind::Armor,
            class: Some(Class::Titan),
            slot: Some(Slot::Helmet),
            exotic: false,
        };
        let asset = json!({ "gear": ["g.js"], "content": [{ "geometry": geometry }] });
        (placement, name.to_owned(), asset)
    }

    #[test]
    fn reissues_share_a_look_key_and_other_models_do_not() {
        let key = |(placement, name, asset): (Placement, String, serde_json::Value)| {
            look_key(placement, &name, &asset)
        };
        let original = key(armor("Helm", &["a.tgxm", "b.tgxm"]));
        // The same files in another order, in another content block: same look.
        let (placement, name, _) = armor("Helm", &[]);
        let reordered =
            json!({ "content": [{ "geometry": ["b.tgxm"] }, { "geometry": ["a.tgxm"] }] });
        assert_eq!(look_key(placement, &name, &reordered), original);
        assert_ne!(key(armor("Helm", &["a.tgxm"])), original);
        assert_ne!(key(armor("Other Helm", &["a.tgxm", "b.tgxm"])), original);
        let (mut placement, name, asset) = armor("Helm", &["a.tgxm", "b.tgxm"]);
        placement.slot = Some(Slot::Arms);
        assert_ne!(look_key(placement, &name, &asset), original);
    }

    #[test]
    fn shaders_are_told_apart_by_their_gear_files() {
        let placement = Placement {
            kind: Kind::Shader,
            class: None,
            slot: None,
            exotic: false,
        };
        let key = |gear: &str| look_key(placement, "Dye", &json!({ "gear": [gear] }));
        assert_eq!(key("a.js"), key("a.js"));
        assert_ne!(key("a.js"), key("b.js"));
    }
}
