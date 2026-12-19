//! The Pose tab: a preset, a clip playing, and the joints a drag on the stage turns.

use std::sync::Arc;
use std::time::Duration;

use gpui::{Context, IntoElement, RenderImage, div, img, prelude::*};

use super::Shell;
use super::workers::ClockRunning;
use crate::item;
use dfl_types::pose::{JointId, PoseAngles};
use glubus_ui::gpui::ActionButton;
use glubus_ui::gpui::tokens::{self, px};

impl Shell {
    /// The pose the stage stands in, as the viewer takes it.
    pub(super) fn angles_pose(angles: &PoseAngles) -> Option<viewer::Pose> {
        let joints: Vec<viewer::Joint> = angles
            .bones()
            .map(|(bone, degrees)| viewer::Joint {
                bone: bone.to_owned(),
                degrees,
            })
            .collect();
        (!joints.is_empty()).then_some(viewer::Pose { joints })
    }

    /// The joints whose markers the web always shows: everything but the
    /// fingers, their bundle and the weapon grip.
    pub(super) fn marker_joints() -> Vec<JointId> {
        JointId::all()
            .into_iter()
            .filter(|joint| {
                let label = joint.label();
                !label.contains("finger") && !label.contains("Thumb") && !label.contains("grip")
            })
            .collect()
    }

    /// Where every marker stands in the model, for the current angles.
    pub(super) fn rebuild_joints(&mut self) {
        self.joint_points.clear();
        let Some(scene) = &self.scene else {
            return;
        };
        let Some(skeleton) = &scene.skeleton else {
            return;
        };
        let Some(pose) = Self::angles_pose(&self.joint_angles) else {
            return;
        };
        let rig = viewer::Rig::new(skeleton, &pose);
        for joint in Self::marker_joints() {
            if let Some(index) = skeleton.index(&joint.marker_bone()) {
                self.joint_points.push((joint, rig.position(index)));
            }
        }
    }

    /// The stage's rect in window pixels: the joint dots live inside it.
    pub fn set_stage_geometry(&mut self, origin: (f32, f32), size: (f32, f32)) {
        self.stage_origin = origin;
        self.stage_size = size;
    }

    /// Where a joint's marker is on the stage, in stage pixels.
    #[must_use]
    pub fn joint_point(&self, joint: JointId) -> Option<(f32, f32)> {
        let camera = self.camera?;
        let point = self
            .joint_points
            .iter()
            .find(|(known, _)| *known == joint)?
            .1;
        let aspect = self.stage_size.0 / self.stage_size.1.max(1.0);
        let at = camera.project(point, aspect)?;
        Some((at[0] * self.stage_size.0, at[1] * self.stage_size.1))
    }

    /// The joint whose 44 px touch target holds `local`.
    #[must_use]
    pub fn joint_under(&self, local: (f32, f32)) -> Option<JointId> {
        Self::marker_joints()
            .into_iter()
            .filter_map(|joint| {
                let point = self.joint_point(joint)?;
                let distance = (point.0 - local.0).powi(2) + (point.1 - local.1).powi(2);
                (distance <= 22.0 * 22.0).then_some((distance, joint))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, joint)| joint)
    }

    /// Turns `joint` by a pointer delta, in degrees: horizontal on the
    /// rest pose's first axis, vertical on the second. Only that joint's.
    pub fn drag_joint(&mut self, joint: JointId, dx: f32, dy: f32) {
        let mut angles = self.joint_angles.get(joint);
        angles[0] += dx * 0.6;
        angles[1] += dy * 0.6;
        self.joint_angles.turn(joint, angles, false);
        self.pose = Self::angles_pose(&self.joint_angles);
        if let Some(scene) = &mut self.scene {
            scene.pose.clone_from(&self.pose);
        }
        if let Some(stage) = &mut self.stage_view {
            stage.set_pose(self.pose.clone());
        }
        self.rebuild_joints();
        self.stage_dirty = true;
    }

    /// The camera's yaw, for the test that an orbit still works.
    #[must_use]
    pub fn camera_yaw(&self) -> Option<f32> {
        self.camera.map(|camera| camera.yaw)
    }

    /// The angles of a joint, as a test reads them.
    #[must_use]
    pub fn joint_angles_of(&self, joint: JointId) -> [f32; 3] {
        self.joint_angles.get(joint)
    }

    /// The capture harness's joint: the weapon arm's elbow, turned.
    pub fn demo_joint(&mut self) {
        let joint = JointId::default_choice();
        self.joint_drag = Some(joint);
        self.drag_joint(joint, 18.0, 6.0);
    }

    /// A press on a pose tile: the stage stands in the pose, the animation
    /// stops, and a frame is owed.
    pub fn choose_pose(&mut self, preset: dfl_types::pose::Preset) {
        self.panel.pose = preset;
        self.panel.animation = None;
        self.panel.playing = false;
        self.playing = false;
        self.clip = None;
        self.clip_time = 0.0;
        self.joint_angles = PoseAngles::preset(preset);
        self.pose = Self::angles_pose(&self.joint_angles);
        self.rebuild_joints();
        if let Some(scene) = &mut self.scene {
            scene.pose.clone_from(&self.pose);
            scene.clip = None;
        }
        if let Some(stage) = &mut self.stage_view {
            stage.set_pose(self.pose.clone());
            stage.set_clip(None);
        }
        self.stage_dirty = true;
    }

    /// A press on an animation tile: the clip plays over the skeleton. The
    /// clip is fetched on its own thread the first time, the tile shows
    /// selected meanwhile.
    pub fn choose_animation(&mut self, animation: dfl_types::motion::Animation) {
        self.panel.animation = Some(animation);
        self.panel.playing = true;
        self.playing = true;
        self.pose = None;
        self.clip_time = 0.0;
        self.joint_drag = None;
        if let Some(scene) = &mut self.scene {
            scene.pose = None;
        }
        if let Some(stage) = &mut self.stage_view {
            stage.set_pose(None);
        }
        self.stage_dirty = true;
        if self.clip_loading.is_some() {
            return;
        }
        let origin = self.origin.clone();
        let clip = animation.clip().to_owned();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender
                .send(item::load_animation(&origin, &clip).map_err(|error| error.to_string()));
        });
        self.clip_loading = Some((receiver, std::time::Instant::now()));
    }

    /// Play/pause of the chosen animation.
    pub fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
        self.panel.playing = playing && self.panel.animation.is_some();
        if self.panel.playing {
            self.stage_dirty = true;
        }
    }

    /// The animation clock: seconds into the clip, a frame owed while it
    /// runs.
    pub fn advance(&mut self, dt: f32) {
        if self.panel.animation.is_some() && self.panel.playing && self.clip.is_some() {
            self.clip_time += dt;
            self.stage_dirty = true;
        }
    }

    /// Whether the stage has an animation to play.
    #[must_use]
    pub fn animating(&self) -> bool {
        self.panel.animation.is_some()
    }

    /// Installs a clip the loader fetched. Returns whether it landed.
    pub fn poll_animation(&mut self) -> bool {
        let Some((receiver, started)) = &self.clip_loading else {
            return false;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.clip_loading = None;
                self.status = "animation failed: the loader stopped".to_owned();
                return true;
            }
        };
        let elapsed = started.elapsed().as_secs_f32();
        self.clip_loading = None;
        match result {
            Ok((skeleton, clip)) => {
                if let Some(scene) = &mut self.scene {
                    scene.skeleton = Some(skeleton.clone());
                    scene.clip = Some(clip.clone());
                    scene.pose = None;
                }
                if let Some(stage) = &mut self.stage_view {
                    stage.set_skeleton(Some(skeleton.clone()));
                    stage.set_clip(Some(clip.clone()));
                }
                self.clip = Some(clip);
                self.clip_time = 0.0;
                self.stage_dirty = true;
                self.status = format!("animation in {elapsed:.1} s");
                true
            }
            Err(error) => {
                self.panel.animation = None;
                self.panel.playing = false;
                self.playing = false;
                self.status = format!("animation failed after {elapsed:.1} s: {error}");
                true
            }
        }
    }

    /// The stick figure of a pose or animation, rasterised once.
    pub(super) fn glyph(&self, key: &'static str) -> Arc<RenderImage> {
        if let Some(image) = self.glyphs.borrow().get(key) {
            return image.clone();
        }
        let image = crate::glyph::image(key);
        self.glyphs.borrow_mut().insert(key, image.clone());
        image
    }

    /// The Pose tab: the ready-made poses as tiles, the play control and
    /// every animation the web lists, gestures then dances. A press poses
    /// the stage or plays a clip; the list scrolls in the column.
    pub(super) fn pose_panel(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let width = ((tokens::COL_W
            - 2.0 * (tokens::PANEL_PAD + tokens::HAIRLINE)
            - 2.0 * tokens::TILES_GAP)
            / 3.0)
            .max(tokens::TILES_MIN)
            - tokens::HAIRLINE;
        let tile = |id: (&'static str, usize),
                    label: &'static str,
                    key: &'static str,
                    selected: bool,
                    playing: bool| {
            let mut tile = div()
                .id(id)
                .flex()
                .flex_col()
                .items_center()
                .gap(px(tokens::POSE_GAP))
                .w(px(width))
                .py(px(tokens::POSE_PAD_Y))
                .rounded(px(tokens::POSE_RADIUS))
                .border_1()
                .border_color(if selected {
                    tokens::ACCENT
                } else {
                    tokens::TILE_LINE
                })
                .bg(tokens::TILE_BG)
                .cursor_pointer()
                .text_size(px(tokens::TILE_NAME_FS))
                .text_color(if selected {
                    tokens::TEXT
                } else {
                    tokens::TEXT_2
                })
                .hover(|style| style.border_color(tokens::TILE_LINE_HOVER))
                .child(
                    img(self.glyph(key))
                        .w(px(tokens::FS_XL * 1.75))
                        .h(px(tokens::FS_XL * 2.4))
                        .opacity(if selected { 1.0 } else { 0.72 }),
                )
                .child(if playing {
                    format!("{label} ▶")
                } else {
                    label.to_owned()
                });
            if selected {
                tile = tile.bg(tokens::PLATE_ACTIVE);
            }
            tile
        };
        let mut poses = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tokens::TILES_GAP));
        for (index, preset) in dfl_types::pose::Preset::ALL.into_iter().enumerate() {
            let label = preset.label();
            let selected = self.panel.pose == preset && self.panel.animation.is_none();
            poses = poses.child(
                tile(("pose", index), label, preset.key(), selected, false).on_click(cx.listener(
                    move |this, _event, _window, cx| {
                        this.choose_pose(preset);
                        cx.notify();
                    },
                )),
            );
        }
        let playing = self.panel.playing;
        let play = ActionButton::new(if playing { "Pause" } else { "Play" })
            .disabled(self.panel.animation.is_none())
            .on_press(cx.listener(|this, _event, _window, cx| {
                let playing = !this.panel.playing;
                this.set_playing(playing);
                if playing {
                    Self::run_clock(cx);
                }
                cx.notify();
            }));
        let mut emotes = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tokens::TILES_GAP));
        let mut dances = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tokens::TILES_GAP));
        for (index, animation) in dfl_types::motion::Animation::ALL.into_iter().enumerate() {
            let label = animation.label();
            let selected = self.panel.animation == Some(animation);
            let playing = selected && self.panel.playing;
            let cell = tile(
                ("animation", index),
                label,
                animation.id(),
                selected,
                playing,
            )
            .on_click(cx.listener(move |this, _event, _window, cx| {
                if this.panel.animation == Some(animation) {
                    let playing = !this.panel.playing;
                    this.set_playing(playing);
                    if playing {
                        Self::run_clock(cx);
                    }
                } else {
                    this.choose_animation(animation);
                    Self::run_clock(cx);
                    Self::watch_workers(cx);
                }
                cx.notify();
            }));
            if animation.is_dance() {
                dances = dances.child(cell);
            } else {
                emotes = emotes.child(cell);
            }
        }
        let section = |label: &'static str| {
            div()
                .text_size(px(tokens::SECTION_FS))
                .font_weight(tokens::weight(tokens::SECTION_WEIGHT))
                .text_color(tokens::TEXT_3)
                .mt(px(tokens::TILE_PANEL_GAP))
                .child(label)
        };
        div()
            .id("pose-scroll")
            .flex()
            .flex_col()
            .gap(px(tokens::TILE_PANEL_GAP))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(section("POSES"))
            .child(poses)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .mt(px(tokens::TILE_PANEL_GAP))
                    .child(section("ANIMATIONS"))
                    .child(play),
            )
            .child(
                div()
                    .text_size(px(tokens::FS_XS))
                    .text_color(tokens::TEXT_3)
                    .child(if self.clip_loading.is_some() {
                        "loading the clip…"
                    } else if self.panel.animation.is_some() {
                        "a clip plays over the pose"
                    } else {
                        "press a tile; the stage moves"
                    }),
            )
            .child(section("EMOTES"))
            .child(emotes)
            .child(section("DANCES"))
            .child(dances)
            .into_any_element()
    }

    /// The animation clock: a frame every 33 ms while the clip plays.
    pub(super) fn run_clock(cx: &mut Context<Self>) {
        if cx
            .try_global::<ClockRunning>()
            .is_some_and(|flag| flag.0.get())
        {
            return;
        }
        cx.default_global::<ClockRunning>().0.set(true);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                let more = this
                    .update(cx, |this, cx| {
                        let running = this.panel.playing && this.clip.is_some();
                        if running {
                            this.advance(0.033);
                            cx.notify();
                        } else {
                            cx.default_global::<ClockRunning>().0.set(false);
                        }
                        running
                    })
                    .unwrap_or(false);
                if !more {
                    break;
                }
            }
        })
        .detach();
    }
}
