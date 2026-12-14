//! The outfit as the API stores it (format v1), and the editor's reactive
//! copy of it. The wire types mirror `server::models::outfits`; a server test
//! checks both read each other's JSON.

use std::collections::{BTreeMap, HashMap};

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    motion::Animation,
    pose::{JointId, PoseAngles, Preset},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Titan,
    Hunter,
    Warlock,
}

impl Class {
    pub const ALL: [Self; 3] = [Self::Titan, Self::Hunter, Self::Warlock];

    /// The class whose [`Self::as_str`] is `text`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|class| class.as_str() == text)
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Titan => "titan",
            Self::Hunter => "hunter",
            Self::Warlock => "warlock",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Titan => "Titan",
            Self::Hunter => "Hunter",
            Self::Warlock => "Warlock",
        }
    }

    /// Armor shown in an empty slot, never saved: the Intrepid sets (early
    /// Destiny 2 legendaries, complete for every class).
    #[must_use]
    pub fn default_armor(self, slot: Slot) -> u32 {
        match (self, slot) {
            (Self::Titan, Slot::Helmet) => 2_882_705_174,
            (Self::Titan, Slot::Arms) => 4_086_798_823,
            (Self::Titan, Slot::Chest) => 3_937_103_377,
            (Self::Titan, Slot::Legs) => 2_839_604_521,
            (Self::Titan, Slot::ClassItem) => 1_837_565_996,
            (Self::Hunter, Slot::Helmet) => 1_394_425_388,
            (Self::Hunter, Slot::Arms) => 590_299_877,
            (Self::Hunter, Slot::Chest) => 1_855_737_147,
            (Self::Hunter, Slot::Legs) => 513_068_903,
            (Self::Hunter, Slot::ClassItem) => 637_013_970,
            (Self::Warlock, Slot::Helmet) => 2_856_645_651,
            (Self::Warlock, Slot::Arms) => 349_652_258,
            (Self::Warlock, Slot::Chest) => 3_876_766_470,
            (Self::Warlock, Slot::Legs) => 2_859_832_156,
            (Self::Warlock, Slot::ClassItem) => 324_248_047,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Body {
    Male,
    Female,
}

impl Body {
    pub const ALL: [Self; 2] = [Self::Male, Self::Female];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Male => "male",
            Self::Female => "female",
        }
    }

    /// The body whose [`Self::as_str`] is `text`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|body| body.as_str() == text)
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Male => "Male",
            Self::Female => "Female",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Helmet,
    Arms,
    Chest,
    Legs,
    ClassItem,
}

impl Slot {
    /// In viewer slot order.
    pub const ALL: [Self; 5] = [
        Self::Helmet,
        Self::Arms,
        Self::Chest,
        Self::Legs,
        Self::ClassItem,
    ];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Helmet => "helmet",
            Self::Arms => "arms",
            Self::Chest => "chest",
            Self::Legs => "legs",
            Self::ClassItem => "class_item",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Helmet => "Helmet",
            Self::Arms => "Gauntlets",
            Self::Chest => "Chest Armor",
            Self::Legs => "Leg Armor",
            Self::ClassItem => "Class Item",
        }
    }

    /// Position in [`Slot::ALL`] and in the viewer's slots.
    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }
}

/// What a slot wears.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub item: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ornament: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader: Option<u32>,
}

/// The weapon in the guardian's hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeaponPiece {
    pub item: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader: Option<u32>,
}

/// The weapon every guardian holds unless another is chosen: Choir of One.
pub const DEFAULT_WEAPON: u32 = 3_698_448_090;

/// Outfit format v1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Payload {
    /// Always 1.
    pub v: u8,
    pub class: Class,
    pub body: Body,
    #[serde(default)]
    pub slots: BTreeMap<Slot, Piece>,
    /// `None`: [`DEFAULT_WEAPON`], undyed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weapon: Option<WeaponPiece>,
    /// `None` (with no animation): the default stance, shown as
    /// [`Preset::SHOWCASE`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose: Option<PoseAngles>,
    /// The id of an animation (see [`Animation`]) that plays on the guardian
    /// instead of `pose`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<String>,
}

impl Payload {
    /// The items the stage loads for the filled slots and the weapon: each
    /// model (the ornament's when set) and shader.
    #[must_use]
    pub fn shown_items(&self) -> std::collections::BTreeSet<u32> {
        let weapon = self
            .weapon
            .as_ref()
            .map_or((DEFAULT_WEAPON, None), |w| (w.item, w.shader));
        self.slots
            .values()
            .map(|piece| (piece.ornament.unwrap_or(piece.item), piece.shader))
            .chain(std::iter::once(weapon))
            .flat_map(|(model, shader)| std::iter::once(model).chain(shader))
            .collect()
    }
}

/// A saved outfit, as `GET /api/outfits/{code}` returns it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SharedOutfit {
    pub code: String,
    pub name: String,
    pub payload: Payload,
    /// Path of the preview image on the server, if it has one.
    #[serde(default)]
    pub image: Option<String>,
}

/// The editor's choice for one slot. Ornament and shader need an item.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SlotPick {
    pub item: Option<u32>,
    pub ornament: Option<u32>,
    pub shader: Option<u32>,
}

impl From<&Piece> for SlotPick {
    fn from(piece: &Piece) -> Self {
        Self {
            item: Some(piece.item),
            ornament: piece.ornament,
            shader: piece.shader,
        }
    }
}

/// The editor's weapon: `None` holds [`DEFAULT_WEAPON`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WeaponPick {
    pub item: Option<u32>,
    pub shader: Option<u32>,
}

impl From<&WeaponPiece> for WeaponPick {
    fn from(weapon: &WeaponPiece) -> Self {
        Self {
            item: Some(weapon.item),
            shader: weapon.shader,
        }
    }
}

impl WeaponPick {
    /// The weapon shown.
    #[must_use]
    pub fn model(self) -> u32 {
        self.item.unwrap_or(DEFAULT_WEAPON)
    }
}

/// What can be picked: for an armor slot, armor, ornament and shader; for
/// the weapon, weapon and shader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Armor,
    Ornament,
    Shader,
    Weapon,
}

impl Kind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Armor => "armor",
            Self::Ornament => "ornament",
            Self::Shader => "shader",
            Self::Weapon => "weapon",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Armor => "Armor",
            Self::Ornament => "Ornament",
            Self::Shader => "Shader",
            Self::Weapon => "Weapon",
        }
    }

    /// Searches of this kind are narrowed to the class and slot.
    #[must_use]
    pub fn per_slot(self) -> bool {
        matches!(self, Self::Armor | Self::Ornament)
    }
}

/// Display data of a catalog entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    pub name: String,
    pub icon: Option<String>,
    pub exotic: bool,
    /// Where the item comes from, when the catalog knows.
    #[serde(default)]
    pub source: Option<String>,
    /// Whether one of its dyes is animated in game.
    #[serde(default)]
    pub animated: bool,
}

/// The slot (`None`: the weapon) and kind the picker is choosing for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickerTarget {
    pub slot: Option<Slot>,
    pub kind: Kind,
}

impl PickerTarget {
    #[must_use]
    pub fn title(self) -> String {
        let place = self.slot.map_or("Weapon", Slot::label);
        if self.kind == Kind::Weapon {
            place.to_owned()
        } else {
            format!("{place}: {}", self.kind.label())
        }
    }
}

/// The editor's tabs. The wide layout keeps the armor slots in view and has
/// the other two in the side column; the phone layout shows one of the
/// three at a time in the panel under the stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelTab {
    Armor,
    Outfit,
    Pose,
}

impl PanelTab {
    /// The tabs of the wide layout's side column.
    pub const SIDE: [Self; 2] = [Self::Outfit, Self::Pose];
    /// The tabs of the phone layout, in order.
    pub const PHONE: [Self; 3] = [Self::Armor, Self::Outfit, Self::Pose];

    /// The tab's name in the side column.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Armor => "Armor",
            Self::Outfit => "Outfit",
            Self::Pose => "Pose",
        }
    }

    /// The tab's name on the phone.
    #[must_use]
    pub fn phone_label(self) -> &'static str {
        match self {
            Self::Outfit => "Look",
            Self::Armor | Self::Pose => self.label(),
        }
    }

    /// The tab the side column shows while this one is current: the armor
    /// has no tab there, the column keeps to the outfit.
    #[must_use]
    pub fn side(self) -> Self {
        match self {
            Self::Armor => Self::Outfit,
            Self::Outfit | Self::Pose => self,
        }
    }

    /// The name the phone layout's styles pick the panel by.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Armor => "armor",
            Self::Outfit => "look",
            Self::Pose => "pose",
        }
    }
}

/// The editor on screen, if any, for what lives outside it (the navigation
/// bar's character import). Provided by `App`; `EditorView` fills it.
#[derive(Debug, Clone, Copy)]
pub struct ActiveEditor(pub RwSignal<Option<Editor>>);

/// Reactive editor state. Copy: every field is a signal.
#[derive(Debug, Clone, Copy)]
pub struct Editor {
    pub class: RwSignal<Class>,
    pub body: RwSignal<Body>,
    pub slots: [RwSignal<SlotPick>; 5],
    pub weapon: RwSignal<WeaponPick>,
    /// Names and icons of the entries seen so far, by hash.
    pub labels: RwSignal<HashMap<u32, Label>>,
    pub picker: RwSignal<Option<PickerTarget>>,
    pub tab: RwSignal<PanelTab>,
    /// How the guardian stands; saved with the outfit.
    pub pose: RwSignal<PoseAngles>,
    /// An animation playing on the guardian instead of `pose`; saved with
    /// the outfit.
    pub animation: RwSignal<Option<Animation>>,
    /// The animation moves (else it holds its frame).
    pub playing: RwSignal<bool>,
    /// The pose tab's joint adjustments are open: the joints show on the
    /// stage.
    pub adjusting: RwSignal<bool>,
    /// The joint the pose sliders turn, also picked on the stage.
    pub joint: RwSignal<JointId>,
    /// Pose edits apply to both sides of the body.
    pub symmetric: RwSignal<bool>,
}

impl Editor {
    #[must_use]
    pub fn new(payload: Option<&Payload>) -> Self {
        let pick = |slot: Slot| {
            let piece = payload.and_then(|p| p.slots.get(&slot));
            RwSignal::new(piece.map_or_else(SlotPick::default, SlotPick::from))
        };
        let class = payload.map_or(Class::Titan, |p| p.class);
        let body = payload.map_or(Body::Male, |p| p.body);
        let weapon = payload
            .and_then(|p| p.weapon.as_ref())
            .map_or_else(WeaponPick::default, WeaponPick::from);
        // A new outfit stands as the editor's default; a saved one without
        // a pose, as the gallery shows it.
        let pose = match payload {
            None => PoseAngles::preset(Preset::DEFAULT),
            Some(payload) => payload
                .pose
                .clone()
                .unwrap_or_else(|| PoseAngles::preset(Preset::SHOWCASE)),
        };
        let animation = payload
            .and_then(|p| p.animation.as_deref())
            .and_then(Animation::find);
        Self {
            class: RwSignal::new(class),
            body: RwSignal::new(body),
            slots: Slot::ALL.map(pick),
            weapon: RwSignal::new(weapon),
            labels: RwSignal::new(HashMap::new()),
            picker: RwSignal::new(None),
            tab: RwSignal::new(PanelTab::Armor),
            pose: RwSignal::new(pose),
            animation: RwSignal::new(animation),
            playing: RwSignal::new(true),
            adjusting: RwSignal::new(false),
            joint: RwSignal::new(JointId::default_choice()),
            symmetric: RwSignal::new(false),
        }
    }

    #[must_use]
    pub fn slot(&self, slot: Slot) -> RwSignal<SlotPick> {
        self.slots[slot.index()]
    }

    /// Replaces the outfit with `payload`: class, body, the five slots and
    /// the weapon. The pose and the animation stay unless the payload has
    /// either.
    pub fn load(&self, payload: &Payload) {
        self.class.set(payload.class);
        self.body.set(payload.body);
        for slot in Slot::ALL {
            self.slot(slot).set(
                payload
                    .slots
                    .get(&slot)
                    .map_or_else(SlotPick::default, SlotPick::from),
            );
        }
        self.weapon.set(
            payload
                .weapon
                .as_ref()
                .map_or_else(WeaponPick::default, WeaponPick::from),
        );
        if let Some(pose) = &payload.pose {
            self.pose.set(pose.clone());
        }
        if payload.pose.is_some() || payload.animation.is_some() {
            self.animation
                .set(payload.animation.as_deref().and_then(Animation::find));
            self.playing.set(true);
        }
    }

    /// Stops the animation on the frame shown, which becomes the pose:
    /// joints can then be turned from there. No animation: nothing to do.
    pub fn freeze(&self) {
        if self.animation.get_untracked().is_none() {
            return;
        }
        #[cfg(feature = "hydrate")]
        if let Some(pose) = crate::stage::frozen_pose() {
            self.pose.set(pose);
        }
        self.animation.set(None);
    }

    /// A new outfit of `class` and `body`: every slot and the weapon empty,
    /// the editor's default stance, the picker closed.
    pub fn start(&self, class: Class, body: Body) {
        self.class.set(class);
        self.body.set(body);
        for slot in self.slots {
            slot.set(SlotPick::default());
        }
        self.weapon.set(WeaponPick::default());
        self.pose.set(PoseAngles::preset(Preset::DEFAULT));
        self.animation.set(None);
        self.playing.set(true);
        self.picker.set(None);
    }

    /// Sets the `target.kind` choice of `target.slot`; a new armor piece
    /// drops the ornament, which may not fit it. An ornament or a shader on
    /// an empty slot dresses the class's default armor, the piece the stage
    /// already shows there, which becomes the slot's piece.
    pub fn choose(&self, target: PickerTarget, hash: Option<u32>) {
        let Some(slot) = target.slot else {
            self.weapon.update(|pick| match target.kind {
                Kind::Shader => pick.shader = hash,
                _ => pick.item = hash,
            });
            return;
        };
        self.slot(slot).update(|pick| match target.kind {
            Kind::Armor | Kind::Weapon => {
                if pick.item != hash {
                    pick.ornament = None;
                }
                pick.item = hash;
                if hash.is_none() {
                    pick.shader = None;
                }
            }
            Kind::Ornament | Kind::Shader => {
                if hash.is_some() && pick.item.is_none() {
                    pick.item = Some(self.class.get_untracked().default_armor(slot));
                }
                if target.kind == Kind::Ornament {
                    pick.ornament = hash;
                } else {
                    pick.shader = hash;
                }
            }
        });
    }

    /// The outfit to save.
    #[must_use]
    pub fn payload(&self) -> Payload {
        let slots = Slot::ALL
            .into_iter()
            .filter_map(|slot| {
                let pick = self.slot(slot).get_untracked();
                pick.item.map(|item| {
                    (
                        slot,
                        Piece {
                            item,
                            ornament: pick.ornament,
                            shader: pick.shader,
                        },
                    )
                })
            })
            .collect();
        let weapon = self.weapon.get_untracked();
        Payload {
            v: 1,
            class: self.class.get_untracked(),
            body: self.body.get_untracked(),
            slots,
            weapon: (weapon != WeaponPick::default()).then(|| WeaponPiece {
                item: weapon.model(),
                shader: weapon.shader,
            }),
            pose: Some(self.pose.get_untracked()).filter(|pose| {
                self.animation.get_untracked().is_some()
                    || *pose != PoseAngles::preset(Preset::DEFAULT)
            }),
            animation: self
                .animation
                .get_untracked()
                .map(|animation| animation.id().to_owned()),
        }
    }

    /// The pose the outfit's preview shows: the showcase stance when the
    /// outfit keeps the default one, else `None` (what the stage shows).
    #[must_use]
    pub fn preview_pose(&self) -> Option<PoseAngles> {
        let payload = self.payload();
        (payload.pose.is_none() && payload.animation.is_none())
            .then(|| PoseAngles::preset(Preset::SHOWCASE))
    }

    /// The name of `hash`, or its number until it is known.
    #[must_use]
    pub fn label(&self, hash: u32) -> String {
        self.labels
            .with(|labels| labels.get(&hash).map(|l| l.name.clone()))
            .unwrap_or_else(|| format!("#{hash}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(json: serde_json::Value) -> Payload {
        serde_json::from_value(json).expect("valid payload")
    }

    #[test]
    fn load_replaces_the_whole_outfit_but_keeps_the_pose() {
        // Signals need an owner when the server's features (sandboxed
        // arenas) are on, as in workspace test runs.
        Owner::new().with(load_replaces_the_whole_outfit);
    }

    fn load_replaces_the_whole_outfit() {
        let editor = Editor::new(Some(&payload(serde_json::json!({
            "v": 1, "class": "titan", "body": "male",
            "slots": { "legs": { "item": 7, "shader": 8 } },
            "weapon": { "item": 9, "shader": 8 },
        }))));
        let pose = PoseAngles::preset(Preset::HandOnHip);
        editor.pose.set(pose.clone());

        editor.load(&payload(serde_json::json!({
            "v": 1, "class": "hunter", "body": "female",
            "slots": { "helmet": { "item": 1, "ornament": 2, "shader": 3 } },
        })));

        assert_eq!(editor.class.get_untracked(), Class::Hunter);
        assert_eq!(editor.body.get_untracked(), Body::Female);
        assert_eq!(
            editor.slot(Slot::Helmet).get_untracked(),
            SlotPick {
                item: Some(1),
                ornament: Some(2),
                shader: Some(3)
            }
        );
        assert_eq!(editor.slot(Slot::Legs).get_untracked(), SlotPick::default());
        assert_eq!(editor.weapon.get_untracked(), WeaponPick::default());
        assert_eq!(editor.pose.get_untracked(), pose);
    }

    #[test]
    fn the_default_stance_is_saved_as_none_and_shown_as_the_showcase() {
        Owner::new().with(|| {
            let editor = Editor::new(None);
            assert_eq!(
                editor.pose.get_untracked(),
                PoseAngles::preset(Preset::DEFAULT)
            );
            let saved = editor.payload();
            assert_eq!(saved.pose, None);
            assert_eq!(
                editor.preview_pose(),
                Some(PoseAngles::preset(Preset::SHOWCASE))
            );
            let reopened = Editor::new(Some(&saved));
            assert_eq!(
                reopened.pose.get_untracked(),
                PoseAngles::preset(Preset::SHOWCASE)
            );

            // A chosen pose is saved, and the preview shows what the stage
            // does.
            editor.pose.set(PoseAngles::preset(Preset::CrossedLegs));
            assert_eq!(
                editor.payload().pose,
                Some(PoseAngles::preset(Preset::CrossedLegs))
            );
            assert_eq!(editor.preview_pose(), None);
        });
    }

    #[test]
    fn a_shader_on_an_empty_slot_dresses_the_default_armor() {
        Owner::new().with(|| {
            let editor = Editor::new(None);
            let target = |kind| PickerTarget {
                slot: Some(Slot::Arms),
                kind,
            };
            editor.choose(target(Kind::Shader), Some(3001));
            let pick = editor.slot(Slot::Arms).get_untracked();
            let class = editor.class.get_untracked();
            assert_eq!(pick.item, Some(class.default_armor(Slot::Arms)));
            assert_eq!(pick.shader, Some(3001));

            // Back to no shader: the piece stays what the stage shows.
            editor.choose(target(Kind::Shader), None);
            let pick = editor.slot(Slot::Arms).get_untracked();
            assert_eq!(pick.item, Some(class.default_armor(Slot::Arms)));
            assert_eq!(pick.shader, None);

            // An ornament on another empty slot does the same.
            editor.choose(
                PickerTarget {
                    slot: Some(Slot::Helmet),
                    kind: Kind::Ornament,
                },
                Some(2001),
            );
            let pick = editor.slot(Slot::Helmet).get_untracked();
            assert_eq!(pick.item, Some(class.default_armor(Slot::Helmet)));
            assert_eq!(pick.ornament, Some(2001));
        });
    }

    #[test]
    fn the_animation_is_saved_and_restored_with_the_outfit() {
        Owner::new().with(|| {
            let editor = Editor::new(Some(&payload(serde_json::json!({
                "v": 1, "class": "titan", "body": "male", "animation": "wave",
            }))));
            assert_eq!(editor.animation.get_untracked(), Animation::find("wave"));
            assert_eq!(editor.payload().animation.as_deref(), Some("wave"));

            // An id this build does not know plays nothing.
            editor.load(&payload(serde_json::json!({
                "v": 1, "class": "titan", "body": "male", "animation": "moonwalk",
            })));
            assert_eq!(editor.animation.get_untracked(), None);
            assert_eq!(editor.payload().animation, None);

            // A pose replaces the animation; an outfit with neither keeps it.
            editor.animation.set(Animation::find("bow"));
            editor.load(&payload(serde_json::json!({
                "v": 1, "class": "titan", "body": "male",
            })));
            assert_eq!(editor.animation.get_untracked(), Animation::find("bow"));
            editor.load(&payload(serde_json::json!({
                "v": 1, "class": "titan", "body": "male", "pose": { "b_head": [1.0, 0.0, 0.0] },
            })));
            assert_eq!(editor.animation.get_untracked(), None);
        });
    }
}
