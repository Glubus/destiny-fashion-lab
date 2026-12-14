//! What a guardian is: a class and a body morphology.

use serde::{Deserialize, Serialize};

/// A guardian class. Bungie's `classType` is 0, 1, 2 in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Titan,
    Hunter,
    Warlock,
}

impl Class {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Titan => "titan",
            Self::Hunter => "hunter",
            Self::Warlock => "warlock",
        }
    }

    /// Class of a Bungie `classType`.
    #[must_use]
    pub const fn from_class_type(class_type: i32) -> Option<Self> {
        match class_type {
            0 => Some(Self::Titan),
            1 => Some(Self::Hunter),
            2 => Some(Self::Warlock),
            _ => None,
        }
    }

    /// Class of its [`as_str`](Self::as_str) spelling.
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token {
            "titan" => Some(Self::Titan),
            "hunter" => Some(Self::Hunter),
            "warlock" => Some(Self::Warlock),
            _ => None,
        }
    }
}

/// Body morphology: every armor piece has a male and a female geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Body {
    Male,
    Female,
}

impl Body {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Male => "male",
            Self::Female => "female",
        }
    }
}
