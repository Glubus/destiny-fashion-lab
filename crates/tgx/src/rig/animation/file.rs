//! The JSON layout of an animation file.

use serde::Deserialize;

use super::Local;
use crate::{Error, axes::y_up, axes::y_up_w};

/// The animations of a file; only the first is used.
#[derive(Deserialize)]
pub(super) struct File(pub(super) Vec<Animation>);

#[derive(Deserialize)]
pub(super) struct Animation {
    pub(super) static_bone_data: BoneData,
    pub(super) animated_bone_data: BoneData,
}

/// Frames of a bone set, and the bone each entry of a frame moves.
#[derive(Deserialize)]
pub(super) struct BoneData {
    transform_stream_header: Header,
    rotation_control_map: Vec<usize>,
    translation_control_map: Vec<usize>,
}

#[derive(Deserialize)]
struct Header {
    streams: Streams,
}

#[derive(Deserialize)]
struct Streams {
    frames: Vec<Frame>,
}

#[derive(Deserialize)]
pub(super) struct Frame {
    rotations: Vec<[f32; 4]>,
    translations: Vec<[f32; 3]>,
}

impl BoneData {
    /// The frames, once checked that every frame has one entry per mapped
    /// bone and that the maps stay inside a skeleton of `bones` bones.
    ///
    /// # Errors
    /// [`Error::Animation`] when they do not.
    pub(super) fn checked_frames(&self, bones: usize) -> Result<&[Frame], Error> {
        let frames = &self.transform_stream_header.streams.frames;
        let fits = |map: &[usize]| map.iter().all(|&bone| bone < bones);
        if !fits(&self.rotation_control_map) || !fits(&self.translation_control_map) {
            return Err(Error::Animation("a control map names a missing bone"));
        }
        let matches = frames.iter().all(|frame| {
            frame.rotations.len() == self.rotation_control_map.len()
                && frame.translations.len() == self.translation_control_map.len()
        });
        if matches {
            Ok(frames)
        } else {
            Err(Error::Animation("a frame does not match its control map"))
        }
    }

    /// Writes the bones `frame` moves into `locals`, in Y-up axes.
    ///
    /// # Panics
    /// When the control maps name a bone past `locals`; see
    /// [`Self::checked_frames`].
    pub(super) fn apply(&self, locals: &mut [Local], frame: &Frame) {
        for (&bone, &rotation) in self.rotation_control_map.iter().zip(&frame.rotations) {
            locals[bone].rotation = y_up_w(rotation);
        }
        for (&bone, &translation) in self.translation_control_map.iter().zip(&frame.translations) {
            locals[bone].translation = y_up(translation);
        }
    }
}
