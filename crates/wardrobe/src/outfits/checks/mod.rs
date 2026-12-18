//! The rules an outfit's payload must follow, checked against the catalog.

mod piece;
mod pose;
mod problems;

pub use problems::Problems;

use loco_rs::prelude::*;

use crate::outfits::Payload;
use crate::{Error, OutfitError};
use catalog::items;
use catalog::items::ModelExt as _;
use piece::check_weapon;
use pose::check_pose;

impl Payload {
    /// Checks every slot against the catalog: the item is armor of the
    /// outfit's class and of this slot; the ornament fits this slot and
    /// class (or is shared), and an exotic ornament needs an exotic item;
    /// the shader is a shader. The weapon is a weapon and its shader a
    /// shader; the pose turns at most `POSE_MAX_BONES` bones with
    /// well-formed names, by finite angles within ±`ANGLE_LIMIT`; the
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
}
