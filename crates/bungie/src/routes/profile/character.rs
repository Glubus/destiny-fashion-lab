//! One character of the profile (component 200).

use dfl_types::guardian::{Body, Class};

use crate::prelude::*;

/// One character of the profile (component 200).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Character {
    pub character_id: String,
    pub class_type: i32,
    #[serde(default)]
    pub gender_type: i32,
    #[serde(default)]
    pub light: i32,
    pub emblem_path: Option<String>,
    pub emblem_background_path: Option<String>,
    /// ISO 8601: sorts chronologically as text.
    #[serde(default)]
    pub date_last_played: String,
}

impl Character {
    /// `None` for a class type this site does not know.
    #[must_use]
    pub fn class(&self) -> Option<Class> {
        Class::from_class_type(self.class_type)
    }

    /// Bungie's `genderType` is 0 male, 1 female.
    #[must_use]
    pub fn body(&self) -> Body {
        if self.gender_type == 1 {
            Body::Female
        } else {
            Body::Male
        }
    }
}
