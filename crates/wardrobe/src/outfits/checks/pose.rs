//! The rules of a pose.

use crate::OutfitError;
use crate::outfits::PoseAngles;

/// Most bones a pose may turn (the skeleton has 72).
pub(super) const POSE_MAX_BONES: usize = 128;
/// Longest bone name, in bytes.
pub(super) const BONE_NAME_MAX: usize = 48;
/// Largest joint angle, in degrees either way.
pub(super) const ANGLE_LIMIT: f64 = 360.0;

pub(super) fn check_pose(pose: &PoseAngles) -> std::result::Result<(), OutfitError> {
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
