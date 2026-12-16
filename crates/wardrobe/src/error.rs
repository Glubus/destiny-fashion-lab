//! What the wardrobe fails with: [`OutfitError`] for an outfit that breaks a
//! rule (the client's to fix, answered field by field), [`Error`] for
//! storing and reading.

use std::fmt;

use catalog::items::Slot;
use dfl_types::guardian::Class;
use loco_rs::storage::StorageError;

/// The part of an outfit a rule is about: the key of the `errors` map the
/// client reads on a `422`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Field {
    Name,
    /// The format version, `v`.
    Version,
    /// An armor slot.
    Slot(Slot),
    Weapon,
    Pose,
    Animation,
    Image,
    /// What a character wears, read from Bungie: not a field of a posted
    /// outfit, so no `errors` map has it.
    Gear,
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Name => "name",
            Self::Version => "v",
            Self::Slot(slot) => slot.as_str(),
            Self::Weapon => "weapon",
            Self::Pose => "pose",
            Self::Animation => "animation",
            Self::Image => "image",
            Self::Gear => "gear",
        })
    }
}

/// A rule an outfit breaks. [`Self::field`] says where, `Display` says why,
/// in the words the client shows.
#[derive(Debug, thiserror::Error)]
pub enum OutfitError {
    #[error("name is empty")]
    NameEmpty,
    #[error("name is longer than {max} characters")]
    NameTooLong { max: usize },
    #[error("unsupported outfit version {0}")]
    UnsupportedVersion(u8),
    #[error("unknown item {hash}")]
    UnknownItem { field: Field, hash: u32 },
    #[error("{hash} is not a {expected}")]
    WrongKind {
        field: Field,
        hash: u32,
        expected: &'static str,
    },
    #[error("item {item} is not {} {}", .class.as_str(), .slot.as_str())]
    ItemMisfit { slot: Slot, item: u32, class: Class },
    #[error("ornament {hash} {misfit}")]
    OrnamentMisfit {
        slot: Slot,
        hash: u32,
        misfit: String,
    },
    #[error("pose turns more than {max} bones")]
    PoseTooManyBones { max: usize },
    #[error("{bone:?} is not a bone name")]
    BoneName { bone: String },
    #[error("{bone}: angles must be within ±{limit}°")]
    AngleLimit { bone: String, limit: f64 },
    #[error("unknown animation")]
    UnknownAnimation,
    #[error("image is larger than {max} bytes")]
    ImageTooLarge { max: usize },
    #[error("image is not base64")]
    ImageNotBase64(#[source] base64::DecodeError),
    /// The bytes are not a complete WebP file.
    #[error("image is not a WebP")]
    ImageNotWebp,
    /// The header of the WebP file cannot be read.
    #[error("image is not a WebP")]
    ImageUnreadable(#[source] imagesize::ImageError),
    #[error("image is {width}×{height}, not {}×{}", .expected.0, .expected.1)]
    ImageSize {
        width: usize,
        height: usize,
        expected: (usize, usize),
    },
    /// A worn armor piece the catalog does not list as armor.
    #[error("this armor is not in the catalog")]
    ArmorNotInCatalog,
    /// A worn weapon the catalog does not list as a weapon.
    #[error("this weapon is not in the catalog")]
    WeaponNotInCatalog,
    /// A worn armor piece of another class or slot than its bucket.
    #[error("{name} is not {} armor for this slot", .class.as_str())]
    ArmorMisfit { name: String, class: Class },
    /// A catalog hash outside `u32`.
    #[error("{name} has an unusable hash")]
    UnusableHash {
        name: String,
        #[source]
        source: std::num::TryFromIntError,
    },
}

impl OutfitError {
    /// Where the rule was broken.
    #[must_use]
    pub const fn field(&self) -> Field {
        match self {
            Self::NameEmpty | Self::NameTooLong { .. } => Field::Name,
            Self::UnsupportedVersion(_) => Field::Version,
            Self::UnknownItem { field, .. } | Self::WrongKind { field, .. } => *field,
            Self::ItemMisfit { slot, .. } | Self::OrnamentMisfit { slot, .. } => Field::Slot(*slot),
            Self::PoseTooManyBones { .. } | Self::BoneName { .. } | Self::AngleLimit { .. } => {
                Field::Pose
            }
            Self::UnknownAnimation => Field::Animation,
            Self::ImageTooLarge { .. }
            | Self::ImageNotBase64(_)
            | Self::ImageNotWebp
            | Self::ImageUnreadable(_)
            | Self::ImageSize { .. } => Field::Image,
            Self::ArmorNotInCatalog
            | Self::WeaponNotInCatalog
            | Self::ArmorMisfit { .. }
            | Self::UnusableHash { .. } => Field::Gear,
        }
    }
}

/// Why an outfit could not be read, stored or shown.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// No outfit has this code, or the outfit has no image.
    #[error("no such outfit")]
    NotFound,
    /// Every share code drawn was taken.
    #[error("no unused share code was drawn")]
    AlreadyExists,
    #[error("the database failed")]
    Db(#[from] sea_orm::DbErr),
    #[error("the catalog failed")]
    Catalog(#[from] catalog::Error),
    /// The preview image could not be stored or read.
    #[error("the outfit image's storage failed")]
    Image(#[source] StorageError),
    /// The outfit's payload does not serialise.
    #[error("the outfit's payload is not JSON")]
    Payload(#[from] serde_json::Error),
    /// A DIM link that leads to no outfit, for a reason the visitor can act on.
    #[error(transparent)]
    DimLink(#[from] crate::dim_loadout::LinkError),
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;

    use super::*;

    fn text(err: &OutfitError) -> (Field, String) {
        (err.field(), err.to_string())
    }

    #[test]
    fn every_rule_names_its_field_and_keeps_its_words() {
        let misfit = OutfitError::ItemMisfit {
            slot: Slot::Arms,
            item: 7,
            class: Class::Titan,
        };
        let cases = [
            (OutfitError::NameEmpty, Field::Name, "name is empty"),
            (
                OutfitError::NameTooLong { max: 64 },
                Field::Name,
                "name is longer than 64 characters",
            ),
            (
                OutfitError::UnsupportedVersion(2),
                Field::Version,
                "unsupported outfit version 2",
            ),
            (
                OutfitError::UnknownItem {
                    field: Field::Weapon,
                    hash: 9,
                },
                Field::Weapon,
                "unknown item 9",
            ),
            (
                OutfitError::WrongKind {
                    field: Field::Slot(Slot::Helmet),
                    hash: 9,
                    expected: "shader",
                },
                Field::Slot(Slot::Helmet),
                "9 is not a shader",
            ),
            (misfit, Field::Slot(Slot::Arms), "item 7 is not titan arms"),
            (
                OutfitError::OrnamentMisfit {
                    slot: Slot::Legs,
                    hash: 3,
                    misfit: "is exotic".to_owned(),
                },
                Field::Slot(Slot::Legs),
                "ornament 3 is exotic",
            ),
            (
                OutfitError::PoseTooManyBones { max: 128 },
                Field::Pose,
                "pose turns more than 128 bones",
            ),
            (
                OutfitError::BoneName {
                    bone: "Head".to_owned(),
                },
                Field::Pose,
                "\"Head\" is not a bone name",
            ),
            (
                OutfitError::AngleLimit {
                    bone: "b_head".to_owned(),
                    limit: 360.0,
                },
                Field::Pose,
                "b_head: angles must be within ±360°",
            ),
            (
                OutfitError::UnknownAnimation,
                Field::Animation,
                "unknown animation",
            ),
            (
                OutfitError::ImageTooLarge { max: 524_288 },
                Field::Image,
                "image is larger than 524288 bytes",
            ),
            (
                OutfitError::ImageNotWebp,
                Field::Image,
                "image is not a WebP",
            ),
            (
                OutfitError::ImageSize {
                    width: 10,
                    height: 20,
                    expected: (1200, 630),
                },
                Field::Image,
                "image is 10×20, not 1200×630",
            ),
            (
                OutfitError::ArmorNotInCatalog,
                Field::Gear,
                "this armor is not in the catalog",
            ),
            (
                OutfitError::WeaponNotInCatalog,
                Field::Gear,
                "this weapon is not in the catalog",
            ),
            (
                OutfitError::ArmorMisfit {
                    name: "Helm".to_owned(),
                    class: Class::Hunter,
                },
                Field::Gear,
                "Helm is not hunter armor for this slot",
            ),
        ];
        for (err, field, words) in cases {
            assert_eq!(text(&err), (field, words.to_owned()), "{err:?}");
        }
    }

    #[test]
    fn the_causes_of_an_image_or_a_hash_are_kept() {
        let base64 = crate::outfits::PreviewImage::from_base64("not base64!").unwrap_err();
        assert_eq!(base64.to_string(), "image is not base64");
        assert!(base64.source().is_some());

        let unusable = OutfitError::UnusableHash {
            name: "Odd".to_owned(),
            source: u32::try_from(-1_i64).unwrap_err(),
        };
        assert_eq!(unusable.to_string(), "Odd has an unusable hash");
        assert!(unusable.source().is_some());
        assert_eq!(unusable.field(), Field::Gear);
    }

    #[test]
    fn a_version_that_is_not_one_reads_as_a_rule() {
        let err = crate::outfits::V1::try_from(2).unwrap_err();
        assert_eq!(err.field(), Field::Version);
    }
}
