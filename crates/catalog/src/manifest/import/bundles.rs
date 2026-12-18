use std::collections::{HashMap, HashSet};

use crate::manifest::definition::Definition;

/// The source of what Eververse sells, cleaned (see [`clean_source`](super::clean_source)).
const EVERVERSE: &str = "Eververse";
/// `itemTypeDisplayName` of an Eververse bundle and of a Bright Engram, in
/// the [`LANGUAGE`](super::LANGUAGE) of the definitions read.
const PACKAGE: &str = "Package";
const BRIGHT_ENGRAM: &str = "Bright Engram";

/// Where Eververse sells each item, read from what the packages (its
/// bundles) and the Bright Engrams hold.
#[derive(Default)]
pub(super) struct Bundles {
    /// Item hash → name of the package holding it; of several, the first by
    /// name.
    packages: HashMap<u32, String>,
    bright_engrams: HashSet<u32>,
}

impl Bundles {
    pub(super) fn read(&mut self, definition: &Definition) {
        let Some(preview) = &definition.preview else {
            return;
        };
        match definition.item_type_display_name.as_str() {
            PACKAGE => {
                let name = &definition.display_properties.name;
                if name.is_empty() {
                    return;
                }
                for hash in preview.held() {
                    let kept = self.packages.entry(hash).or_insert_with(|| name.clone());
                    if name < kept {
                        kept.clone_from(name);
                    }
                }
            }
            BRIGHT_ENGRAM => self.bright_engrams.extend(preview.held()),
            _ => {}
        }
    }

    /// `source`, with where in Eververse when Eververse sells the item: its
    /// bundle ("Eververse (Polar Wolf Set)"), else the Bright Engrams.
    pub(super) fn detail(&self, hash: u32, source: String) -> String {
        if source != EVERVERSE {
            return source;
        }
        if let Some(package) = self.packages.get(&hash) {
            format!("{source} ({package})")
        } else if self.bright_engrams.contains(&hash) {
            format!("{source} (Bright Engrams)")
        } else {
            source
        }
    }
}
