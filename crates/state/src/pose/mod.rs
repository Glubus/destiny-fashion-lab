//! The pose editor's model: the joints the panel offers, the ready-made
//! poses, and the angles set on the skeleton's bones. Angles are degrees
//! about the rest pose's axes (x toward the guardian's left, y up, z
//! forward); see `viewer::Joint`.

mod angles;
mod joints;
mod presets;

pub use self::{
    angles::PoseAngles,
    joints::{AXES, Drag, JointId, JointTip, Side, Tip},
    presets::Preset,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn joint(label: &str) -> JointId {
        JointId::all()
            .into_iter()
            .find(|joint| joint.label() == label)
            .unwrap_or_else(|| panic!("no joint {label}"))
    }

    #[test]
    fn edits_turn_one_side_unless_symmetric() {
        let left = joint("Left shoulder");
        let right = joint("Right shoulder");
        let mut angles = PoseAngles::default();

        angles.set(right, 0, 45.0, false);
        assert_eq!(angles.get(right), [45.0, 0.0, 0.0]);
        assert_eq!(angles.get(left), [0.0; 3], "one side only");

        angles.set(left, 2, -30.0, true);
        angles.set(left, 1, 10.0, true);
        assert_eq!(angles.get(left), [0.0, 10.0, -30.0]);
        assert_eq!(angles.get(right), [0.0, -10.0, 30.0], "mirrored");

        // Back to zero, a bone leaves the pose.
        angles.turn(left, [0.0; 3], true);
        assert_eq!(angles.bones().count(), 0);
    }

    #[test]
    fn finger_joints_turn_all_their_segments() {
        let mut angles = PoseAngles::default();
        angles.set(joint("Right index finger"), 0, 40.0, false);
        let bones: Vec<_> = angles.bones().map(|(bone, _)| bone.to_owned()).collect();
        assert_eq!(bones, ["b_r_index_1", "b_r_index_2", "b_r_index_3"]);
    }

    #[test]
    fn hand_markers_show_only_while_that_hand_is_edited() {
        let thumb = joint("Left thumb");
        assert!(!thumb.shows_marker(joint("Left elbow")));
        assert!(!thumb.shows_marker(joint("Right wrist")));
        assert!(thumb.shows_marker(joint("Left wrist")));
        assert!(thumb.shows_marker(joint("Left index finger")));
        assert!(joint("Left knee").shows_marker(joint("Head")));
    }
}
