use super::presets::FINGERS;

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
    pub(super) label: &'static str,
    /// Skeleton bones, turned together; without their `b_l_` / `b_r_`
    /// prefix when `sided`. The first one's angles are the joint's, its
    /// position marks the joint on the stage.
    pub(super) bones: &'static [&'static str],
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
    pub(super) fn prefix(self) -> &'static str {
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
    pub(super) side: Side,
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

    pub(super) fn mirror(self) -> Option<Self> {
        let side = match self.side {
            Side::Center => return None,
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        };
        Some(Self { side, ..self })
    }

    pub(super) fn bones(self) -> impl Iterator<Item = String> {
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
pub(super) fn mirrored([x, y, z]: [f32; 3]) -> [f32; 3] {
    [x, -y, -z]
}
