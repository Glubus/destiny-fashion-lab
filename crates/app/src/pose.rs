//! The pose editor's model: the joints the panel offers, the ready-made
//! poses, and the angles set on the skeleton's bones. Angles are degrees
//! about the rest pose's axes (x toward the guardian's left, y up, z
//! forward); see `viewer::Joint`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// What follows the pointer when a joint is dragged: the end of the bone
/// it turns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tip {
    /// Where this bone starts (side-prefixed like the joint's bones).
    Bone(&'static str),
    /// This far from the joint in the rest pose, in meters: bones without
    /// a child (head, toes).
    Offset([f32; 3]),
}

/// When a joint's marker shows on the stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marker {
    Always,
    /// Only while a joint of the same hand is chosen: hands are crowded.
    Hand,
    /// Chosen from the list only (it would cover another marker).
    Never,
}

/// What a joint of the panel turns.
struct JointKind {
    label: &'static str,
    /// Skeleton bones, turned together; without their `b_l_` / `b_r_`
    /// prefix when `sided`. The first one's angles are the joint's, its
    /// position marks the joint on the stage.
    bones: &'static [&'static str],
    sided: bool,
    tip: Tip,
    marker: Marker,
    drag: DragKind,
}

/// What dragging a joint's marker turns (joints by index in `JOINTS`,
/// same side).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragKind {
    Bend,
    Swing(usize),
    Reach(usize, usize),
}

const NECK: usize = 1;
const UPPER_CHEST: usize = 2;
const CHEST: usize = 3;
const CLAVICLE: usize = 6;
const SHOULDER: usize = 7;
const ELBOW: usize = 8;
const WRIST: usize = 9;
const HIP: usize = 16;
const KNEE: usize = 17;
const ANKLE: usize = 18;

const JOINTS: [JointKind; 21] = [
    center("Head", &["b_head"], Tip::Offset([0.0, 0.22, 0.0])).swing(NECK),
    center("Neck", &["b_neck_1"], Tip::Bone("b_head")).swing(UPPER_CHEST),
    center("Upper chest", &["b_spine_3"], Tip::Bone("b_neck_1")).swing(CHEST),
    center("Chest", &["b_spine_2"], Tip::Bone("b_spine_3")),
    center("Waist", &["b_spine_1"], Tip::Bone("b_spine_2")),
    center("Pelvis", &["b_pelvis"], Tip::Bone("b_spine_1")),
    sided("Clavicle", &["clav"], Tip::Bone("upperarm"), Marker::Always),
    sided(
        "Shoulder",
        &["upperarm"],
        Tip::Bone("forearm"),
        Marker::Always,
    )
    .swing(CLAVICLE),
    sided("Elbow", &["forearm"], Tip::Bone("hand"), Marker::Always).swing(SHOULDER),
    sided("Wrist", &["hand"], Tip::Bone("middle_1"), Marker::Always).reach(SHOULDER, ELBOW),
    sided(
        "Thumb",
        &["thumb_1", "thumb_2", "thumb_3"],
        Tip::Bone("thumb_2"),
        Marker::Hand,
    ),
    sided(
        "Index finger",
        &["index_1", "index_2", "index_3"],
        Tip::Bone("index_2"),
        Marker::Hand,
    ),
    sided(
        "Middle finger",
        &["middle_1", "middle_2", "middle_3"],
        Tip::Bone("middle_2"),
        Marker::Hand,
    ),
    sided(
        "Ring finger",
        &["ring_1", "ring_2", "ring_3"],
        Tip::Bone("ring_2"),
        Marker::Hand,
    ),
    sided(
        "Little finger",
        &["pinky_1", "pinky_2", "pinky_3"],
        Tip::Bone("pinky_2"),
        Marker::Hand,
    ),
    sided(
        "All fingers",
        &FINGERS,
        Tip::Bone("middle_2"),
        Marker::Never,
    ),
    sided("Hip", &["thigh"], Tip::Bone("calf"), Marker::Always),
    sided("Knee", &["calf"], Tip::Bone("foot"), Marker::Always).swing(HIP),
    sided("Ankle", &["foot"], Tip::Bone("toe"), Marker::Always).reach(HIP, KNEE),
    sided(
        "Toes",
        &["toe"],
        Tip::Offset([0.0, 0.0, 0.08]),
        Marker::Always,
    )
    .swing(ANKLE),
    // Turns the weapon in the hand; its marker would cover the wrist's.
    JointKind {
        label: "Weapon grip",
        bones: &["b_r_grip"],
        sided: false,
        tip: Tip::Offset([0.0, 0.0, 0.2]),
        marker: Marker::Never,
        drag: DragKind::Bend,
    },
];

const fn center(label: &'static str, bones: &'static [&'static str], tip: Tip) -> JointKind {
    JointKind {
        label,
        bones,
        sided: false,
        tip,
        marker: Marker::Always,
        drag: DragKind::Bend,
    }
}

const fn sided(
    label: &'static str,
    bones: &'static [&'static str],
    tip: Tip,
    marker: Marker,
) -> JointKind {
    JointKind {
        label,
        bones,
        sided: true,
        tip,
        marker,
        drag: DragKind::Bend,
    }
}

impl JointKind {
    /// Dragging the marker turns `parent` instead, keeping the marker
    /// under the pointer.
    const fn swing(self, parent: usize) -> Self {
        Self {
            drag: DragKind::Swing(parent),
            ..self
        }
    }

    /// Dragging the marker bends the limb `upper` / `lower` to bring it
    /// under the pointer.
    const fn reach(self, upper: usize, lower: usize) -> Self {
        Self {
            drag: DragKind::Reach(upper, lower),
            ..self
        }
    }
}

/// What dragging a joint's marker turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drag {
    /// The joint itself: its tip moves as the pointer does.
    Bend,
    /// This joint, so that the dragged marker stays under the pointer.
    Swing(JointId),
    /// These two joints of a limb (upper, lower), so that the dragged
    /// marker (hand, foot) stays under the pointer.
    Reach(JointId, JointId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Center,
    Left,
    Right,
}

impl Side {
    fn prefix(self) -> &'static str {
        match self {
            Self::Center => "",
            Self::Left => "b_l_",
            Self::Right => "b_r_",
        }
    }
}

/// A joint of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointId {
    kind: usize,
    side: Side,
}

impl JointId {
    /// Every joint, centered ones first, then each sided one left and right.
    #[must_use]
    pub fn all() -> Vec<Self> {
        JOINTS
            .iter()
            .enumerate()
            .flat_map(|(kind, joint)| {
                let sides: &[Side] = if joint.sided {
                    &[Side::Left, Side::Right]
                } else {
                    &[Side::Center]
                };
                sides.iter().map(move |&side| Self { kind, side })
            })
            .collect()
    }

    /// The weapon arm's elbow: what the panel shows first.
    #[must_use]
    pub fn default_choice() -> Self {
        Self {
            kind: ELBOW,
            side: Side::Right,
        }
    }

    #[must_use]
    pub fn label(self) -> String {
        let name = JOINTS[self.kind].label;
        match self.side {
            Side::Center => name.to_owned(),
            Side::Left => format!("Left {}", name.to_lowercase()),
            Side::Right => format!("Right {}", name.to_lowercase()),
        }
    }

    /// Stable form for a `<select>` value.
    #[must_use]
    pub fn key(self) -> String {
        let side = match self.side {
            Side::Center => "c",
            Side::Left => "l",
            Side::Right => "r",
        };
        format!("{}{side}", self.kind)
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::all().into_iter().find(|joint| joint.key() == key)
    }

    #[must_use]
    pub fn has_mirror(self) -> bool {
        self.side != Side::Center
    }

    fn mirror(self) -> Option<Self> {
        let side = match self.side {
            Side::Center => return None,
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        };
        Some(Self { side, ..self })
    }

    fn bones(self) -> impl Iterator<Item = String> {
        let prefix = self.side.prefix();
        JOINTS[self.kind]
            .bones
            .iter()
            .map(move |bone| format!("{prefix}{bone}"))
    }

    /// The joint's first bone: its angles are the joint's, its position
    /// marks the joint on the stage.
    #[must_use]
    pub fn marker_bone(self) -> String {
        self.bones().next().unwrap_or_default()
    }

    #[must_use]
    pub fn tip(self) -> JointTip {
        match JOINTS[self.kind].tip {
            Tip::Bone(bone) => JointTip::Bone(format!("{}{bone}", self.side.prefix())),
            Tip::Offset(offset) => JointTip::Offset(offset),
        }
    }

    #[must_use]
    pub fn drag(self) -> Drag {
        let same_side = |kind| Self { kind, ..self };
        match JOINTS[self.kind].drag {
            DragKind::Bend => Drag::Bend,
            DragKind::Swing(parent) => Drag::Swing(same_side(parent)),
            DragKind::Reach(upper, lower) => Drag::Reach(same_side(upper), same_side(lower)),
        }
    }

    /// Whether the stage shows this joint's marker while `chosen` is the
    /// joint being edited.
    #[must_use]
    pub fn shows_marker(self, chosen: Self) -> bool {
        match JOINTS[self.kind].marker {
            Marker::Always => true,
            Marker::Never => false,
            Marker::Hand => {
                chosen.side == self.side
                    && (chosen.kind == WRIST || JOINTS[chosen.kind].marker != Marker::Always)
            }
        }
    }
}

/// What follows the pointer when a joint is dragged.
#[derive(Debug, Clone, PartialEq)]
pub enum JointTip {
    /// Where this skeleton bone starts.
    Bone(String),
    /// This far from the joint in the rest pose, in meters.
    Offset([f32; 3]),
}

/// The three turns of a joint, with the panel's names: about x, y, z.
pub const AXES: [&str; 3] = ["Bend", "Twist", "Tilt"];

/// The same turn seen on the other side of the body: mirrored across the
/// x = 0 plane, turns about y and z change sign.
fn mirrored([x, y, z]: [f32; 3]) -> [f32; 3] {
    [x, -y, -z]
}

/// Ready-made poses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// Arms along the body, elbows slightly bent.
    Relaxed,
    /// Weight on one leg, a hand on the hip.
    HandOnHip,
    /// One leg crossed over the other.
    CrossedLegs,
    /// Open hands, the weapon held out.
    Presenting,
    /// The pose armor is modeled in: arms out, forearms forward.
    Reset,
}

impl Preset {
    pub const ALL: [Self; 5] = [
        Self::Relaxed,
        Self::HandOnHip,
        Self::CrossedLegs,
        Self::Presenting,
        Self::Reset,
    ];

    /// How a guardian stands in the editor until told otherwise. An outfit
    /// saved so carries no pose ([`Self::SHOWCASE`] then shows it).
    pub const DEFAULT: Self = Self::Relaxed;

    /// How an outfit saved without a pose stands in the gallery and on its
    /// page, and in its preview image.
    pub const SHOWCASE: Self = Self::Presenting;

    /// What names its figure in `glyphs`.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Relaxed => "relaxed",
            Self::HandOnHip => "hand_on_hip",
            Self::CrossedLegs => "crossed_legs",
            Self::Presenting => "presenting",
            Self::Reset => "reset",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Relaxed => "Relaxed",
            Self::HandOnHip => "Hand on hip",
            Self::CrossedLegs => "Crossed legs",
            Self::Presenting => "Presenting",
            Self::Reset => "Reset",
        }
    }
}

/// A ready-made pose: joint angles, and how far each hand's fingers
/// (thumbs aside) curl, as a bend of each finger segment.
struct ReadyPose {
    joints: &'static [(&'static str, [f32; 3])],
    /// Left, right; `None` keeps the fingers `joints` sets.
    curl: Option<[f32; 2]>,
}

const FINGERS: [&str; 12] = [
    "index_1", "index_2", "index_3", "middle_1", "middle_2", "middle_3", "ring_1", "ring_2",
    "ring_3", "pinky_1", "pinky_2", "pinky_3",
];

/// The game's own standing stance: the first frame of the D1 emotes.
const RELAXED: ReadyPose = ReadyPose {
    joints: &[
        ("b_pelvis", [0.0, -17.6, -0.8]),
        ("b_l_thigh", [-8.0, 14.3, 1.1]),
        ("b_r_thigh", [5.3, -2.2, 1.7]),
        ("b_spine_1", [2.4, 5.1, -2.4]),
        ("b_l_calf", [-4.6, -0.4, 0.5]),
        ("b_r_calf", [-1.9, 0.2, -0.2]),
        ("b_spine_2", [-0.4, -3.1, 3.0]),
        ("b_l_foot", [15.2, -2.2, 3.9]),
        ("b_r_foot", [5.5, -4.1, -2.2]),
        ("b_spine_3", [-0.3, -3.0, 3.0]),
        ("b_l_clav", [1.0, -5.0, -0.8]),
        ("b_neck_1", [-0.1, 6.0, 1.6]),
        ("b_r_clav", [0.0, 9.8, 0.0]),
        ("b_l_upperarm", [23.8, 17.4, -25.1]),
        ("b_neck_2", [-0.4, 6.6, -1.4]),
        ("b_r_upperarm", [27.9, -2.9, 16.5]),
        ("b_head", [0.0, 6.0, -3.1]),
        ("b_l_forearm", [19.3, 14.3, 3.7]),
        ("b_r_forearm", [17.0, -12.4, -2.9]),
        ("b_l_hand", [9.3, -0.3, 6.4]),
        ("b_r_hand", [-0.5, 5.7, -8.1]),
        ("b_l_toe", [-1.9, 0.1, -6.1]),
        ("b_r_toe", [-8.5, 1.8, 1.2]),
        ("b_l_thumb_1", [-2.5, 19.1, 5.9]),
        ("b_r_thumb_1", [-2.5, -19.1, -5.9]),
    ],
    curl: None,
};

/// Weight on one leg, a hand on the hip. Body from `emote_toe_tap` frame 50.
const HAND_ON_HIP: ReadyPose = ReadyPose {
    joints: &[
        ("b_pelvis", [-3.2, -10.1, -3.4]),
        ("b_l_thigh", [-5.6, 0.3, -6.5]),
        ("b_r_thigh", [-11.7, 0.8, 1.3]),
        ("b_spine_1", [7.2, -1.0, -3.8]),
        ("b_l_calf", [11.7, 0.8, -1.1]),
        ("b_r_calf", [5.6, -0.4, 0.5]),
        ("b_spine_2", [8.2, -1.6, -1.9]),
        ("b_l_foot", [-3.9, 3.4, 10.8]),
        ("b_r_foot", [0.7, -6.9, 7.4]),
        ("b_spine_3", [8.2, -1.3, -2.1]),
        ("b_l_clav", [0.5, -6.3, -5.4]),
        ("b_neck_1", [5.8, 2.3, -1.2]),
        ("b_r_clav", [1.0, 3.3, -3.6]),
        ("b_l_upperarm", [15.6, -0.6, 2.4]),
        ("b_neck_2", [5.8, 5.3, -4.1]),
        ("b_r_upperarm", [41.7, 8.5, 0.2]),
        ("b_head", [6.2, 4.5, -4.9]),
        ("b_l_forearm", [8.5, 6.0, 1.0]),
        ("b_r_forearm", [-49.0, 47.6, -19.1]),
        ("b_l_hand", [7.0, 6.7, -2.9]),
        ("b_r_hand", [-3.4, 34.5, -11.2]),
        ("b_l_toe", [0.5, 0.3, -0.2]),
        ("b_r_toe", [-1.4, 0.2, -0.1]),
        ("b_l_index_1", [-9.5, 8.9, 4.0]),
        ("b_l_middle_1", [-3.5, 4.3, 3.4]),
        ("b_l_pinky_1", [-1.3, 1.6, 5.1]),
        ("b_l_ring_1", [-0.5, 5.4, 2.0]),
        ("b_l_thumb_1", [-13.7, 5.4, 7.9]),
        ("b_r_index_1", [26.7, 51.5, 48.6]),
        ("b_r_middle_1", [13.5, 46.7, 43.7]),
        ("b_r_pinky_1", [-2.3, 34.0, 41.8]),
        ("b_r_ring_1", [6.2, 41.1, 43.8]),
        ("b_r_thumb_1", [8.1, 14.5, -5.2]),
        ("b_l_index_2", [-9.1, 8.6, 3.8]),
        ("b_l_middle_2", [-3.5, 4.5, 3.4]),
        ("b_l_pinky_2", [-1.1, 3.0, 4.1]),
        ("b_l_ring_2", [-0.9, 1.8, 1.8]),
        ("b_l_thumb_2", [-3.9, -1.0, -2.0]),
        ("b_r_index_2", [28.3, 59.1, 41.8]),
        ("b_r_middle_2", [14.9, 44.0, 36.9]),
        ("b_r_pinky_2", [-2.4, 32.7, 44.2]),
        ("b_r_ring_2", [5.0, 39.5, 40.4]),
        ("b_r_thumb_2", [22.4, -9.4, -14.2]),
        ("b_l_index_3", [-10.1, 9.4, 4.1]),
        ("b_l_middle_3", [-3.5, 4.5, 3.4]),
        ("b_l_pinky_3", [-1.1, 3.0, 4.1]),
        ("b_l_ring_3", [-0.9, 1.8, 1.8]),
        ("b_l_thumb_3", [-2.4, -0.6, -1.2]),
        ("b_r_index_3", [23.8, 35.9, 23.8]),
        ("b_r_middle_3", [14.8, 40.8, 34.1]),
        ("b_r_pinky_3", [-1.8, 31.4, 42.4]),
        ("b_r_ring_3", [6.1, 33.6, 34.5]),
        ("b_r_thumb_3", [39.9, -26.2, -34.6]),
    ],
    curl: None,
};

/// One leg crossed over the other. Body from `emote_toe_tap` frame 226.
const CROSSED_LEGS: ReadyPose = ReadyPose {
    joints: &[
        ("b_pelvis", [-10.2, -22.2, 3.2]),
        ("b_l_thigh", [-0.9, 1.8, -14.2]),
        ("b_r_thigh", [-33.8, -82.7, 41.2]),
        ("b_spine_1", [7.1, -1.1, -6.4]),
        ("b_l_calf", [17.4, 1.1, -1.5]),
        ("b_r_calf", [82.6, 165.1, 175.7]),
        ("b_spine_2", [8.4, -0.6, -6.7]),
        ("b_l_foot", [-9.3, 14.5, 10.8]),
        ("b_r_foot", [30.1, -31.2, -12.5]),
        ("b_spine_3", [8.5, 0.3, -6.6]),
        ("b_l_clav", [-0.8, -7.0, -13.3]),
        ("b_neck_1", [3.7, 8.3, -4.7]),
        ("b_r_clav", [1.1, 5.9, -3.6]),
        ("b_l_upperarm", [18.5, 10.3, 10.1]),
        ("b_neck_2", [3.6, 8.2, 0.4]),
        ("b_r_upperarm", [46.1, 7.6, 3.4]),
        ("b_head", [3.9, 8.0, -1.3]),
        ("b_r_forearm", [-47.3, 44.2, -16.7]),
        ("b_l_hand", [1.5, 3.3, -6.1]),
        ("b_r_hand", [-8.6, 41.4, -26.3]),
        ("b_r_toe", [1.2, 0.2, -0.2]),
        ("b_l_index_1", [16.3, -5.3, -15.0]),
        ("b_l_middle_1", [7.9, -9.8, -10.6]),
        ("b_l_pinky_1", [4.3, -24.4, -19.4]),
        ("b_l_ring_1", [7.6, -12.6, -6.8]),
        ("b_l_thumb_1", [-9.6, 15.2, -4.4]),
        ("b_r_index_1", [26.7, 51.5, 48.6]),
        ("b_r_middle_1", [13.5, 46.7, 43.7]),
        ("b_r_pinky_1", [-2.3, 34.0, 41.8]),
        ("b_r_ring_1", [6.2, 41.1, 43.8]),
        ("b_r_thumb_1", [8.1, 14.5, -5.2]),
        ("b_l_index_2", [1.6, -1.6, -0.8]),
        ("b_l_middle_2", [2.8, -4.0, -3.2]),
        ("b_l_pinky_2", [2.1, -13.6, -18.3]),
        ("b_l_ring_2", [3.9, -9.4, -9.7]),
        ("b_l_thumb_2", [13.0, 4.5, 7.5]),
        ("b_r_index_2", [28.3, 59.1, 41.8]),
        ("b_r_middle_2", [14.9, 44.0, 36.9]),
        ("b_r_pinky_2", [-2.4, 32.7, 44.2]),
        ("b_r_ring_2", [5.0, 39.5, 40.4]),
        ("b_r_thumb_2", [22.4, -9.4, -14.2]),
        ("b_l_index_3", [-11.8, 10.9, 4.7]),
        ("b_l_middle_3", [-5.2, 6.4, 4.9]),
        ("b_l_pinky_3", [0.6, -24.7, -33.2]),
        ("b_l_ring_3", [2.1, -4.5, -4.7]),
        ("b_l_thumb_3", [4.6, 1.4, 2.5]),
        ("b_r_index_3", [23.8, 35.9, 23.8]),
        ("b_r_middle_3", [14.8, 40.8, 34.1]),
        ("b_r_pinky_3", [-1.8, 31.4, 42.4]),
        ("b_r_ring_3", [6.1, 33.6, 34.5]),
        ("b_r_thumb_3", [39.9, -26.2, -34.6]),
    ],
    curl: None,
};

/// Open hands, the weapon held out to show. Body from `oh_please` frame 24.
const PRESENTING: ReadyPose = ReadyPose {
    joints: &[
        ("b_pelvis", [-3.5, -1.3, 1.5]),
        ("b_l_thigh", [-4.0, 2.0, 3.5]),
        ("b_r_thigh", [4.7, -10.5, -3.3]),
        ("b_spine_1", [1.0, 0.3, -2.9]),
        ("b_l_calf", [17.5, 1.1, -1.5]),
        ("b_r_calf", [13.8, -0.9, 1.2]),
        ("b_spine_2", [-2.6, 0.1, 0.2]),
        ("b_l_foot", [-10.6, -2.8, -3.1]),
        ("b_r_foot", [-15.6, -1.4, 1.0]),
        ("b_spine_3", [-2.6, 0.1, 0.2]),
        ("b_l_clav", [0.1, -7.4, 5.6]),
        ("b_neck_1", [-16.7, -5.0, -1.5]),
        ("b_r_clav", [0.5, 5.6, -0.8]),
        ("b_l_upperarm", [14.5, 53.0, -0.7]),
        ("b_neck_2", [-7.9, -3.5, -7.2]),
        ("b_r_upperarm", [0.1, -54.8, 10.0]),
        ("b_head", [-8.6, -6.2, -4.8]),
        ("b_l_forearm", [-40.1, -33.3, 9.7]),
        ("b_r_forearm", [-35.5, 28.0, -6.7]),
        ("b_l_hand", [-8.8, 52.7, -57.7]),
        ("b_r_hand", [-4.8, -39.1, 48.8]),
        ("b_r_toe", [0.0, -0.5, 0.0]),
        ("b_l_index_1", [-6.5, 6.2, 2.9]),
        ("b_l_middle_1", [-5.1, 6.3, 4.8]),
        ("b_l_pinky_1", [-2.2, 5.4, 7.5]),
        ("b_l_ring_1", [-3.6, 6.1, 6.3]),
        ("b_l_thumb_1", [-8.3, -2.0, -4.2]),
        ("b_r_index_1", [-6.5, -6.2, -2.9]),
        ("b_r_middle_1", [-5.1, -6.3, -4.8]),
        ("b_r_pinky_1", [-2.2, -5.4, -7.5]),
        ("b_r_ring_1", [-3.6, -6.1, -6.3]),
        ("b_r_thumb_1", [-8.3, 2.0, 4.2]),
        ("b_l_index_2", [-6.5, 6.2, 2.9]),
        ("b_l_middle_2", [-5.1, 6.3, 4.8]),
        ("b_l_pinky_2", [-2.2, 5.4, 7.5]),
        ("b_l_ring_2", [-3.6, 6.1, 6.3]),
        ("b_l_thumb_2", [-8.3, -2.0, -4.2]),
        ("b_r_index_2", [-6.5, -6.2, -2.9]),
        ("b_r_middle_2", [-5.1, -6.3, -4.8]),
        ("b_r_pinky_2", [-2.2, -5.4, -7.5]),
        ("b_r_ring_2", [-3.6, -6.1, -6.3]),
        ("b_r_thumb_2", [-8.3, 2.0, 4.2]),
        ("b_l_index_3", [-6.5, 6.2, 2.9]),
        ("b_l_middle_3", [-5.1, 6.3, 4.8]),
        ("b_l_pinky_3", [-2.2, 5.4, 7.5]),
        ("b_l_ring_3", [-3.6, 6.1, 6.3]),
        ("b_l_thumb_3", [-8.3, -2.0, -4.2]),
        ("b_r_index_3", [-6.5, -6.2, -2.9]),
        ("b_r_middle_3", [-5.1, -6.3, -4.8]),
        ("b_r_pinky_3", [-2.2, -5.4, -7.5]),
        ("b_r_ring_3", [-3.6, -6.1, -6.3]),
        ("b_r_thumb_3", [-8.3, 2.0, 4.2]),
    ],
    curl: None,
};

/// Angles set on skeleton bones; bones not listed keep the rest pose.
/// Saved with outfits as a map of bone name to angles.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PoseAngles(BTreeMap<String, [f32; 3]>);

impl PoseAngles {
    /// The angles of `preset`.
    #[must_use]
    pub fn preset(preset: Preset) -> Self {
        let ready = match preset {
            Preset::Reset => return Self::default(),
            Preset::Relaxed => &RELAXED,
            Preset::HandOnHip => &HAND_ON_HIP,
            Preset::CrossedLegs => &CROSSED_LEGS,
            Preset::Presenting => &PRESENTING,
        };
        let mut angles = Self(
            ready
                .joints
                .iter()
                .map(|&(bone, angles)| (bone.to_owned(), angles))
                .collect(),
        );
        for (side, curl) in [Side::Left, Side::Right]
            .into_iter()
            .zip(ready.curl.into_iter().flatten())
        {
            for finger in FINGERS {
                angles.write(format!("{}{finger}", side.prefix()), [curl, 0.0, 0.0]);
            }
        }
        angles
    }

    /// The joint's angles: those of its first bone.
    #[must_use]
    pub fn get(&self, joint: JointId) -> [f32; 3] {
        self.0
            .get(&joint.marker_bone())
            .copied()
            .unwrap_or_default()
    }

    /// Sets one axis of `joint`; `symmetric` mirrors the joint onto the
    /// other side of the body.
    pub fn set(&mut self, joint: JointId, axis: usize, degrees: f32, symmetric: bool) {
        let mut angles = self.get(joint);
        angles[axis] = degrees;
        self.turn(joint, angles, symmetric);
    }

    /// Sets every angle of `joint`; `symmetric` as in [`Self::set`].
    pub fn turn(&mut self, joint: JointId, angles: [f32; 3], symmetric: bool) {
        for bone in joint.bones() {
            self.write(bone, angles);
        }
        if symmetric && let Some(mirror) = joint.mirror() {
            for bone in mirror.bones() {
                self.write(bone, mirrored(angles));
            }
        }
    }

    fn write(&mut self, bone: String, angles: [f32; 3]) {
        if angles == [0.0; 3] {
            self.0.remove(&bone);
        } else {
            self.0.insert(bone, angles);
        }
    }

    /// The pose turning each of `joints`' bones.
    pub fn from_joints(joints: impl IntoIterator<Item = (String, [f32; 3])>) -> Self {
        let mut angles = Self::default();
        for (bone, degrees) in joints {
            angles.write(bone, degrees);
        }
        angles
    }

    /// Bone name and angles of every turned bone.
    pub fn bones(&self) -> impl Iterator<Item = (&str, [f32; 3])> {
        self.0.iter().map(|(bone, &angles)| (bone.as_str(), angles))
    }
}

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
