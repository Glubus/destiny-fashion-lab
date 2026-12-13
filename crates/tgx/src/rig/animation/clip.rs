//! Decoded animations and their sampling.

use super::{
    Local,
    file::{BoneData, File, Frame},
    pose,
};
use crate::{Error, Skeleton, io::json};

/// Frames per second of the D1 animations.
pub const FRAME_RATE: f32 = 30.0;

/// The bone whose horizontal travel is taken out of a clip, so that the
/// guardian stays on the spot.
const ROOT: &str = "b_pelvis";

/// A decoded animation: the local transform of every bone at every frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    bone_count: usize,
    frame_count: usize,
    /// `frame_count` frames of `bone_count` locals, frame after frame.
    locals: Vec<Local>,
}

impl Clip {
    /// Decodes an animation file (JSON, possibly behind a byte order mark)
    /// made for `skeleton`.
    ///
    /// # Errors
    /// [`Error::Json`] for invalid JSON, [`Error::Animation`] when the
    /// file does not match the skeleton or holds fewer than two frames.
    pub fn from_json(bytes: &[u8], skeleton: &Skeleton) -> Result<Self, Error> {
        let File(animations) = json::from_slice_with_bom(bytes)?;
        let animation = animations
            .first()
            .ok_or(Error::Animation("the file holds no animation"))?;
        let bone_count = skeleton.bones.len();
        let statics = animation.static_bone_data.checked_frames(bone_count)?;
        let animated = animation.animated_bone_data.checked_frames(bone_count)?;
        let [still] = statics else {
            return Err(Error::Animation("static bones take exactly one frame"));
        };
        if animated.len() < 2 {
            return Err(Error::Animation("an animation needs two frames"));
        }

        let mut base = pose::rest_locals(skeleton);
        let root = skeleton
            .index(ROOT)
            .map(|root| (root, base[root].translation));
        animation.static_bone_data.apply(&mut base, still);
        let mut locals = frames(&base, &animation.animated_bone_data, animated);
        if let Some((root, rest)) = root {
            pose::center(&mut locals, bone_count, root, rest);
        }
        Ok(Self {
            bone_count,
            frame_count: animated.len(),
            locals,
        })
    }

    /// Frames in the file.
    #[must_use]
    pub fn frame_count(&self) -> usize {
        self.frame_count
    }

    /// Length of one loop, in seconds.
    #[must_use]
    pub fn duration(&self) -> f32 {
        self.last_frame() as f32 / FRAME_RATE
    }

    /// The local transform of every bone `seconds` into the clip, looping
    /// (the animations end on their first frame), frames interpolated.
    #[must_use]
    pub fn at(&self, seconds: f32) -> Vec<Local> {
        let period = self.last_frame() as f32;
        self.between((seconds * FRAME_RATE).rem_euclid(period))
    }

    /// Index of the last frame; a clip has at least two.
    fn last_frame(&self) -> usize {
        self.frame_count - 1
    }

    /// The locals of frame `index`.
    fn frame(&self, index: usize) -> &[Local] {
        let start = index * self.bone_count;
        &self.locals[start..start + self.bone_count]
    }

    /// Frames `floor(position)` and the next, interpolated.
    fn between(&self, position: f32) -> Vec<Local> {
        let last = self.last_frame();
        let floor = (position.floor() as usize).min(last);
        let ceil = (floor + 1).min(last);
        let fraction = position - floor as f32;
        self.frame(floor)
            .iter()
            .zip(self.frame(ceil))
            .map(|(a, b)| a.mix(*b, fraction))
            .collect()
    }
}

/// Every animated frame: `base` with the bones `data` moves replaced.
fn frames(base: &[Local], data: &BoneData, animated: &[Frame]) -> Vec<Local> {
    let mut locals = Vec::with_capacity(base.len() * animated.len());
    for frame in animated {
        let start = locals.len();
        locals.extend_from_slice(base);
        data.apply(&mut locals[start..], frame);
    }
    locals
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Bone;

    fn skeleton() -> Skeleton {
        // Bungie's (x, y, z) is (y, z, x) here: the pelvis stands 1 up.
        let bone = |name: &str, parent, translation| Bone {
            name: name.to_owned(),
            parent,
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation,
            scale: 1.0,
        };
        Skeleton {
            bones: vec![
                bone("b_pedestal", None, [0.0; 3]),
                bone("b_pelvis", Some(0), [0.0, 1.0, 0.0]),
                bone("b_head", Some(1), [0.0, 1.5, 0.0]),
            ],
        }
    }

    /// Bone 1 (the pelvis) moves, bone 2 (the head) never does.
    fn file(pelvis: &[[f32; 3]], turns: &[[f32; 4]]) -> Vec<u8> {
        let frames = pelvis
            .iter()
            .zip(turns)
            .map(|(t, r)| serde_json::json!({ "rotations": [r], "translations": [t] }))
            .collect::<Vec<_>>();
        serde_json::to_vec(&serde_json::json!([{
            "static_bone_data": {
                "transform_stream_header": { "streams": { "frames": [
                    { "rotations": [[0.0, 0.0, 0.0, 1.0]], "translations": [] }
                ] } },
                "rotation_control_map": [2],
                "translation_control_map": [],
            },
            "animated_bone_data": {
                "transform_stream_header": { "streams": { "frames": frames } },
                "rotation_control_map": [1],
                "translation_control_map": [1],
            },
        }]))
        .expect("json")
    }

    #[test]
    fn rest_locals_are_relative_to_the_parent() {
        let locals = pose::rest_locals(&skeleton());
        assert_eq!(locals[2].translation, [0.0, 0.5, 0.0]);
        assert_eq!(locals[1].translation, [0.0, 1.0, 0.0]);
    }

    #[test]
    fn decodes_in_our_axes_and_keeps_the_guardian_on_the_spot() {
        let q = [0.0, 0.0, 0.0, 1.0];
        // Bungie (x, y, z) = (forward, left, up) → ours (y, z, x).
        let bytes = file(
            &[[1.0, 0.0, 1.0], [3.0, 0.0, 1.2], [2.0, 0.0, 1.0]],
            &[q, q, q],
        );
        let clip = Clip::from_json(&bytes, &skeleton()).expect("clip");
        assert_eq!(clip.frame_count(), 3);
        // Heights kept, horizontal travel centered on the rest position:
        // forward (our z) averages to 0, sideways (our x) to 0.
        assert_eq!(clip.frame(1)[1].translation[1], 1.2);
        let forward: f32 = (0..3).map(|f| clip.frame(f)[1].translation[2]).sum();
        assert!(forward.abs() < 1e-5, "{forward}");
        // The still head keeps its rest transform.
        assert_eq!(clip.frame(0)[2].translation, [0.0, 0.5, 0.0]);
    }

    #[test]
    fn interpolates_and_loops() {
        let still = [0.0, 0.0, 0.0, 1.0];
        let half = (0.5_f32).sqrt();
        let mut turns = vec![still; 61];
        // Bungie's x is our z.
        turns[30] = [half, 0.0, 0.0, half];
        let height = vec![[0.0, 0.0, 1.0]; 61];
        let clip = Clip::from_json(&file(&height, &turns), &skeleton()).expect("clip");

        assert!((clip.duration() - 2.0).abs() < 1e-6);
        // Halfway to the turn: about half of it.
        let mid = clip.at(29.5 / FRAME_RATE)[1].rotation;
        assert!(mid[2] > 0.1 && mid[2] < half, "{mid:?}");
        let turn = clip.at(1.0)[1].rotation;
        assert!((turn[2] - half).abs() < 1e-5, "{turn:?}");
        // Past the end, the clip starts over.
        assert_eq!(clip.at(0.5), clip.at(0.5 + clip.duration()));
    }

    #[test]
    fn rejects_files_that_do_not_fit_the_skeleton() {
        let mut bytes = file(&[[0.0; 3], [0.0; 3]], &[[0.0, 0.0, 0.0, 1.0]; 2]);
        let two_bones = Skeleton {
            bones: skeleton().bones[..2].to_vec(),
        };
        assert!(matches!(
            Clip::from_json(&bytes, &two_bones),
            Err(Error::Animation(_))
        ));
        bytes.truncate(10);
        assert!(matches!(
            Clip::from_json(&bytes, &skeleton()),
            Err(Error::Json(_))
        ));
    }
}
