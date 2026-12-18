//! The rules an outfit's payload must follow, checked against the catalog.

use std::collections::{BTreeMap, HashMap};

use loco_rs::prelude::*;

use super::payload::{Payload, Piece, PoseAngles, WeaponPiece};
use crate::{Error, Field, OutfitError};
use catalog::items::ModelExt as _;
use catalog::items::{self, Kind, Slot};

/// Most bones a pose may turn (the skeleton has 72).
const POSE_MAX_BONES: usize = 128;
/// Longest bone name, in bytes.
const BONE_NAME_MAX: usize = 48;
/// Largest joint angle, in degrees either way.
const ANGLE_LIMIT: f64 = 360.0;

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

impl Payload {
    /// Checks every slot against the catalog: the item is armor of the
    /// outfit's class and of this slot; the ornament fits this slot and
    /// class (or is shared), and an exotic ornament needs an exotic item;
    /// the shader is a shader. The weapon is a weapon and its shader a
    /// shader; the pose turns at most [`POSE_MAX_BONES`] bones with
    /// well-formed names, by finite angles within ±[`ANGLE_LIMIT`]; the
    /// animation is one the editor plays. The same rules for an outfit that
    /// is saved and for one a share link holds.
    ///
    /// # Errors
    /// Database errors.
    pub async fn problems(&self, db: &DatabaseConnection) -> Result<Problems, Error> {
        let mut problems = Problems::default();
        let catalog = items::Model::find_by_hashes(db, &self.hashes()).await?;
        for (&slot, piece) in &self.slots {
            if let Err(problem) = self.check_piece(slot, piece, &catalog) {
                problems.insert(problem);
            }
        }
        if let Some(weapon) = &self.weapon
            && let Err(problem) = check_weapon(weapon, &catalog)
        {
            problems.insert(problem);
        }
        if let Some(pose) = &self.pose
            && let Err(problem) = check_pose(pose)
        {
            problems.insert(problem);
        }
        if let Some(animation) = &self.animation
            && dfl_types::motion::Animation::find(animation).is_none()
        {
            // The id is not echoed: it may be any length.
            problems.insert(OutfitError::UnknownAnimation);
        }
        Ok(problems)
    }

    fn hashes(&self) -> Vec<u32> {
        let weapon = self.weapon.iter().flat_map(|w| [Some(w.item), w.shader]);
        self.slots
            .values()
            .flat_map(|p| [Some(p.item), p.ornament, p.shader])
            .chain(weapon)
            .flatten()
            .collect()
    }

    fn check_piece(
        &self,
        slot: Slot,
        piece: &Piece,
        catalog: &HashMap<u32, items::Model>,
    ) -> std::result::Result<(), OutfitError> {
        let field = Field::Slot(slot);
        let find = |hash: u32, kind: Kind| find_kind(catalog, field, hash, kind);

        let item = find(piece.item, Kind::Armor)?;
        if item.class.as_deref() != Some(self.class.as_str())
            || item.slot.as_deref() != Some(slot.as_str())
        {
            return Err(OutfitError::ItemMisfit {
                slot,
                item: piece.item,
                class: self.class,
            });
        }
        if let Some(hash) = piece.ornament {
            let ornament = catalog
                .get(&hash)
                .ok_or(OutfitError::UnknownItem { field, hash })?;
            if let Some(misfit) = ornament.ornament_misfit(item) {
                return Err(OutfitError::OrnamentMisfit { slot, hash, misfit });
            }
        }
        if let Some(hash) = piece.shader {
            find(hash, Kind::Shader)?;
        }
        Ok(())
    }
}

fn find_kind(
    catalog: &HashMap<u32, items::Model>,
    field: Field,
    hash: u32,
    kind: Kind,
) -> std::result::Result<&items::Model, OutfitError> {
    match catalog.get(&hash) {
        Some(item) if item.kind == kind.as_str() => Ok(item),
        Some(_) => Err(OutfitError::WrongKind {
            field,
            hash,
            expected: kind.as_str(),
        }),
        None => Err(OutfitError::UnknownItem { field, hash }),
    }
}

fn check_weapon(
    weapon: &WeaponPiece,
    catalog: &HashMap<u32, items::Model>,
) -> std::result::Result<(), OutfitError> {
    find_kind(catalog, Field::Weapon, weapon.item, Kind::Weapon)?;
    if let Some(shader) = weapon.shader {
        find_kind(catalog, Field::Weapon, shader, Kind::Shader)?;
    }
    Ok(())
}

fn check_pose(pose: &PoseAngles) -> std::result::Result<(), OutfitError> {
    if pose.len() > POSE_MAX_BONES {
        return Err(OutfitError::PoseTooManyBones {
            max: POSE_MAX_BONES,
        });
    }
    for (bone, angles) in pose {
        let well_formed = bone.starts_with("b_")
            && bone.len() <= BONE_NAME_MAX
            && bone
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if !well_formed {
            return Err(OutfitError::BoneName { bone: bone.clone() });
        }
        if !angles
            .iter()
            .all(|a| a.is_finite() && a.abs() <= ANGLE_LIMIT)
        {
            return Err(OutfitError::AngleLimit {
                bone: bone.clone(),
                limit: ANGLE_LIMIT,
            });
        }
    }
    Ok(())
}
