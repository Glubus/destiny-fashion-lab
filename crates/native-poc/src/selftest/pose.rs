//! The Pose tab: presets, clips, emote art and joint handles.

use std::collections::BTreeSet;
use std::error::Error;

use dfl_types::motion::Animation;
use dfl_types::pose::{JointId, Preset};

use super::{Checks, Ctx, fnv};
use crate::ui;

const POSE_SIZE: [u32; 2] = [300, 300];

/// A rigged stage the pose checks turn, one after another.
pub struct Posing(ui::Shell);

impl Posing {
    pub fn new(cx: &Ctx) -> Result<Self, Box<dyn Error>> {
        let rigged = cx.load(&[], true)?;
        Ok(Self(cx.bare_shell().with_scene(rigged)))
    }

    /// A fingerprint of every third byte of the stage image; 0 with none.
    fn frame_hash(&mut self) -> u64 {
        self.0.stage_image(POSE_SIZE).map_or(0, |image| {
            image
                .as_bytes(0)
                .map_or(0, |bytes| fnv(bytes.iter().step_by(3).copied()))
        })
    }

    /// Presets really turn the skeleton.
    pub fn presets(&mut self, checks: &mut Checks) {
        let bind = self.frame_hash();
        self.0.choose_pose(Preset::HandOnHip);
        let hip = self.frame_hash();
        self.0.choose_pose(Preset::CrossedLegs);
        let crossed = self.frame_hash();
        checks.check(
            "pose: presets move the stage's skeleton",
            bind != 0 && hip != bind && crossed != hip && crossed != bind,
            &format!("bind {bind:016x}, hand-on-hip {hip:016x}, crossed {crossed:016x}"),
        );
    }

    /// A clip moves it.
    pub fn clip(&mut self, checks: &mut Checks) {
        let wave = Animation::find("wave").expect("the wave animation");
        self.0.choose_animation(wave);
        let wait = std::time::Instant::now();
        while wait.elapsed().as_secs_f32() < 60.0 && !self.0.poll_animation() {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        self.0.advance(0.2);
        let at_two = self.frame_hash();
        self.0.advance(0.4);
        let at_six = self.frame_hash();
        checks.check(
            "pose: a clip plays and its time moves the stage",
            self.0.animating() && at_two != 0 && at_six != at_two,
            &format!("wave {at_two:016x} -> {at_six:016x}"),
        );
    }

    /// Dragging a handle turns one joint and the image, not the camera.
    pub fn joint_drag(&mut self, checks: &mut Checks) {
        let posing = &mut self.0;
        posing.choose_pose(Preset::Relaxed);
        posing.set_stage_geometry((0.0, 0.0), (300.0, 300.0));
        let joint = JointId::default_choice();
        let other = JointId::from_key("4c").expect("the waist");
        let handle = posing.joint_point(joint);
        let hit = handle.is_some_and(|at| posing.joint_under(at) == Some(joint));
        let angles_before = posing.joint_angles_of(joint);
        let other_before = posing.joint_angles_of(other);
        let yaw_before = posing.camera_yaw().unwrap_or(0.0);
        let image_before = self.frame_hash();
        let posing = &mut self.0;
        posing.drag_joint(joint, 20.0, 0.0);
        let angles_after = posing.joint_angles_of(joint);
        let other_after = posing.joint_angles_of(other);
        let image_after = self.frame_hash();
        let yaw_still = self.0.camera_yaw().unwrap_or(0.0);
        checks.check(
            "pose: dragging a joint turns only it and the stage image",
            hit && angles_after != angles_before
                && other_after == other_before
                && image_after != image_before
                && (yaw_still - yaw_before).abs() < f32::EPSILON,
            &format!(
                "{joint:?} at {handle:?}, angles {angles_before:?} -> {angles_after:?}, image {image_before:016x} -> {image_after:016x}"
            ),
        );
    }

    /// Orbiting away from a handle still moves the camera.
    pub fn orbit(&mut self, checks: &mut Checks) {
        let posing = &mut self.0;
        let joint = JointId::default_choice();
        let yaw_before = posing.camera_yaw().unwrap_or(0.0);
        let angles_kept = posing.joint_angles_of(joint);
        posing.drag(5.0, 0.0);
        checks.check(
            "pose: orbiting away from a handle still moves the camera",
            posing
                .camera_yaw()
                .is_some_and(|yaw| (yaw - yaw_before).abs() > 1e-4)
                && posing.joint_angles_of(joint) == angles_kept,
            &format!("yaw {yaw_before:.4} -> {:?}", posing.camera_yaw()),
        );
    }
}

/// Named emotes draw distinct figures, not letters.
pub fn emotes(checks: &mut Checks) {
    let named = ["wave", "dance", "clap", "thumbs_up", "bow"];
    let figures: Vec<Vec<u8>> = named
        .iter()
        .map(|key| crate::glyph::draw(key).into_raw())
        .collect();
    let inked = |bytes: &[u8]| bytes.chunks(4).filter(|pixel| pixel[3] > 0).count();
    let distinct: BTreeSet<&Vec<u8>> = figures.iter().collect();
    checks.check(
        "pose: named emotes draw distinct figures, not letters",
        distinct.len() == named.len() && figures.iter().all(|figure| inked(figure) > 80),
        &format!(
            "{} figures, ink {:?}",
            distinct.len(),
            figures
                .iter()
                .map(|figure| inked(figure))
                .collect::<Vec<_>>()
        ),
    );
}
