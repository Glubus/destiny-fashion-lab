//! The rules an outfit broke, by field.

use std::collections::BTreeMap;

use crate::{Field, OutfitError};

/// Why an outfit was refused: the rule it breaks in each [`Field`], one per
/// field (a later one replaces an earlier one of the same field).
#[derive(Debug, Default)]
pub struct Problems(BTreeMap<Field, OutfitError>);

impl Problems {
    /// Notes a broken rule, in the field it is about.
    pub fn insert(&mut self, error: OutfitError) {
        self.0.insert(error.field(), error);
    }

    /// No rule is broken.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The broken rules, by field.
    pub fn iter(&self) -> impl Iterator<Item = &OutfitError> {
        self.0.values()
    }

    /// The `errors` map of a `422`: the field's name and why, in words.
    #[must_use]
    pub fn into_fields(self) -> BTreeMap<String, String> {
        self.0
            .into_iter()
            .map(|(field, error)| (field.to_string(), error.to_string()))
            .collect()
    }
}
