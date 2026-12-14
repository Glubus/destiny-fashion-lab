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
pub(super) struct ReadyPose {
    pub(super) joints: &'static [(&'static str, [f32; 3])],
    /// Left, right; `None` keeps the fingers `joints` sets.
    pub(super) curl: Option<[f32; 2]>,
}

pub(super) const FINGERS: [&str; 12] = [
    "index_1", "index_2", "index_3", "middle_1", "middle_2", "middle_3", "ring_1", "ring_2",
    "ring_3", "pinky_1", "pinky_2", "pinky_3",
];

/// The game's own standing stance: the first frame of the D1 emotes.
pub(super) const RELAXED: ReadyPose = ReadyPose {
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
pub(super) const HAND_ON_HIP: ReadyPose = ReadyPose {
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
pub(super) const CROSSED_LEGS: ReadyPose = ReadyPose {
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
pub(super) const PRESENTING: ReadyPose = ReadyPose {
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
