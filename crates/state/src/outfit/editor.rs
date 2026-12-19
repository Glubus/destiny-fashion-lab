use super::panel::{PanelTab, PickerTarget};
use dfl_types::game::{Game, ItemId};
use dfl_types::motion::Animation;
use dfl_types::outfit::{
    Body, Class, Kind, Label, Payload, Piece, Slot, SlotPick, WeaponPick, WeaponPiece,
};
use dfl_types::pose::{JointId, PoseAngles, Preset};
use leptos::prelude::*;
use std::collections::{BTreeSet, HashMap};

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
    /// Names and icons of the entries seen so far, by game and hash.
    pub labels: RwSignal<HashMap<ItemId, Label>>,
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

    /// Stops the animation on the frame shown, which becomes the pose
    /// (`frozen_pose` reads it from the stage): joints can then be turned
    /// from there. No animation: nothing to do.
    pub fn freeze(&self, frozen_pose: impl FnOnce() -> Option<PoseAngles>) {
        if self.animation.get_untracked().is_none() {
            return;
        }
        if let Some(pose) = frozen_pose() {
            self.pose.set(pose);
        }
        self.animation.set(None);
    }

    /// A new outfit of `class` and `body` dressed as [`Editor::dress_new`]
    /// says for `game`, the weapon empty, the editor's default stance, the
    /// picker closed.
    pub fn start(&self, class: Class, body: Body, game: Game) {
        self.class.set(class);
        self.body.set(body);
        self.dress_new(game);
        self.weapon.set(WeaponPick::default());
        self.pose.set(PoseAngles::preset(Preset::DEFAULT));
        self.animation.set(None);
        self.playing.set(true);
        self.picker.set(None);
    }

    /// The armor of a new outfit of the class shown: every slot empty for
    /// Destiny 2 (the stage shows the class's default armor), the class's
    /// Destiny 1 set for Destiny 1, without ornament or shader.
    pub fn dress_new(&self, game: Game) {
        let class = self.class.get_untracked();
        for (slot, pick) in Slot::ALL.into_iter().zip(self.slots) {
            pick.set(match game {
                Game::Destiny2 => SlotPick::default(),
                Game::Destiny1 => SlotPick {
                    game,
                    item: Some(class.destiny1_armor(slot)),
                    ornament: None,
                    shader: None,
                },
            });
        }
    }

    /// Sets the `target.kind` choice of `target.slot`; a new armor piece
    /// drops the ornament, which may not fit it, and a piece of the other
    /// game its shader too. An ornament or a shader on an empty slot dresses
    /// the class's default armor, the piece the stage already shows there,
    /// which becomes the slot's piece.
    ///
    /// The games do not mix within a piece: an ornament or a shader of
    /// another game than the slot's piece, and a weapon or a weapon shader
    /// that is not Destiny 2's, are refused (the picker offers none).
    pub fn choose(&self, target: PickerTarget, chosen: Option<ItemId>) {
        let hash = chosen.map(|id| id.hash);
        let Some(slot) = target.slot else {
            if chosen.is_some_and(|id| id.game != Game::Destiny2) {
                return;
            }
            self.weapon.update(|pick| match target.kind {
                Kind::Shader => pick.shader = hash,
                _ => pick.item = hash,
            });
            return;
        };
        let class = self.class.get_untracked();
        let pick = self.slot(slot);
        match target.kind {
            Kind::Armor | Kind::Weapon => pick.update(|pick| {
                let game = chosen.map_or(Game::Destiny2, |id| id.game);
                if pick.item != hash || pick.game != game {
                    pick.ornament = None;
                }
                if hash.is_none() || pick.game != game {
                    pick.shader = None;
                }
                pick.game = game;
                pick.item = hash;
            }),
            Kind::Ornament | Kind::Shader => {
                // An empty slot shows Destiny 2's default armor.
                let piece_game = pick.with_untracked(|pick| {
                    if pick.item.is_some() {
                        pick.game
                    } else {
                        Game::Destiny2
                    }
                });
                if chosen.is_some_and(|id| id.game != piece_game) {
                    return;
                }
                pick.update(|pick| {
                    if hash.is_some() && pick.item.is_none() {
                        pick.game = Game::Destiny2;
                        pick.item = Some(class.default_armor(slot));
                    }
                    if target.kind == Kind::Ornament {
                        pick.ornament = hash;
                    } else {
                        pick.shader = hash;
                    }
                });
            }
        }
    }

    /// The game of what `target` chooses: the slot's piece's for its
    /// ornament and shader (Destiny 2 while the slot is empty), Destiny 2
    /// for the weapon; `None` for the armor itself, of either game.
    #[must_use]
    pub fn locked_game(&self, target: PickerTarget) -> Option<Game> {
        let Some(slot) = target.slot else {
            return Some(Game::Destiny2);
        };
        match target.kind {
            Kind::Armor => None,
            Kind::Weapon => Some(Game::Destiny2),
            Kind::Ornament | Kind::Shader => Some(self.slot(slot).with(|pick| {
                if pick.item.is_some() {
                    pick.game
                } else {
                    Game::Destiny2
                }
            })),
        }
    }

    /// Whether a slot wears a Destiny 1 piece, which DIM and the game do
    /// not take (tracked).
    #[must_use]
    pub fn wears_destiny1(&self) -> bool {
        Slot::ALL.into_iter().any(|slot| {
            self.slot(slot)
                .with(|pick| pick.item.is_some() && pick.game == Game::Destiny1)
        })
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
                            game: pick.game,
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

    /// Every item the slot cards and tiles name or draw: each slot's piece
    /// (the class's default while the slot is empty), ornament and shader,
    /// the weapon (the default one while it is unset) and its shader.
    #[must_use]
    pub fn shown(&self) -> BTreeSet<ItemId> {
        let class = self.class.get();
        let weapon = self.weapon.get();
        let mut shown = BTreeSet::from([ItemId::destiny2(weapon.model())]);
        shown.extend(weapon.shader.map(ItemId::destiny2));
        for slot in Slot::ALL {
            let pick = self.slot(slot).get();
            shown.insert(pick.item.map_or_else(
                || ItemId::destiny2(class.default_armor(slot)),
                |item| pick.id(item),
            ));
            shown.extend(pick.ornament.map(|hash| pick.id(hash)));
            shown.extend(pick.shader.map(|hash| pick.id(hash)));
        }
        shown
    }

    /// The name of `id`, or its number until it is known.
    #[must_use]
    pub fn label(&self, id: ItemId) -> String {
        self.labels
            .with(|labels| labels.get(&id).map(|l| l.name.clone()))
            .unwrap_or_else(|| format!("#{}", id.hash))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dfl_types::outfit::DEFAULT_WEAPON;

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
                game: Game::Destiny2,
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
    fn shown_lists_the_defaults_and_what_dresses_them() {
        Owner::new().with(|| {
            let editor = Editor::new(None);
            let defaults = |class: Class| -> BTreeSet<ItemId> {
                Slot::ALL
                    .into_iter()
                    .map(|slot| class.default_armor(slot))
                    .chain([DEFAULT_WEAPON])
                    .map(ItemId::destiny2)
                    .collect()
            };
            assert_eq!(editor.shown(), defaults(Class::Titan));

            editor.class.set(Class::Hunter);
            assert_eq!(editor.shown(), defaults(Class::Hunter));

            // An ornament shows beside its piece, a shader beside both.
            editor.choose(
                PickerTarget {
                    slot: Some(Slot::Helmet),
                    kind: Kind::Ornament,
                },
                Some(ItemId::destiny2(2001)),
            );
            editor.choose(
                PickerTarget {
                    slot: None,
                    kind: Kind::Shader,
                },
                Some(ItemId::destiny2(3001)),
            );
            let mut expected = defaults(Class::Hunter);
            expected.extend([2001, 3001].map(ItemId::destiny2));
            assert_eq!(editor.shown(), expected);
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
            editor.choose(target(Kind::Shader), Some(ItemId::destiny2(3001)));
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
                Some(ItemId::destiny2(2001)),
            );
            let pick = editor.slot(Slot::Helmet).get_untracked();
            assert_eq!(pick.item, Some(class.default_armor(Slot::Helmet)));
            assert_eq!(pick.ornament, Some(2001));
        });
    }

    #[test]
    fn a_new_destiny1_outfit_wears_its_class_set_and_a_destiny2_one_none() {
        Owner::new().with(|| {
            let editor = Editor::new(None);
            editor.choose(
                PickerTarget {
                    slot: None,
                    kind: Kind::Weapon,
                },
                Some(ItemId::destiny2(9)),
            );
            editor.start(Class::Hunter, Body::Female, Game::Destiny1);
            let saved = editor.payload();
            assert_eq!((saved.class, saved.body), (Class::Hunter, Body::Female));
            assert_eq!(saved.slots.len(), 5);
            for slot in Slot::ALL {
                let piece = &saved.slots[&slot];
                assert_eq!(piece.game, Game::Destiny1);
                assert_eq!(piece.item, Class::Hunter.destiny1_armor(slot));
                assert_eq!((piece.ornament, piece.shader), (None, None));
            }
            // The weapon is the default one, Destiny 2's.
            assert_eq!(saved.weapon, None);

            editor.start(Class::Hunter, Body::Female, Game::Destiny2);
            assert!(editor.payload().slots.is_empty());
        });
    }

    #[test]
    fn a_piece_takes_a_shader_of_its_own_game_only() {
        Owner::new().with(|| {
            let editor = Editor::new(None);
            let target = |kind| PickerTarget {
                slot: Some(Slot::Helmet),
                kind,
            };
            let d1 = |hash| Some(ItemId::new(Game::Destiny1, hash));
            editor.choose(target(Kind::Armor), d1(10));
            assert_eq!(
                editor.locked_game(target(Kind::Shader)),
                Some(Game::Destiny1)
            );

            // A Destiny 2 shader is refused, a Destiny 1 one taken.
            editor.choose(target(Kind::Shader), Some(ItemId::destiny2(20)));
            assert_eq!(editor.slot(Slot::Helmet).get_untracked().shader, None);
            editor.choose(target(Kind::Shader), d1(30));
            let pick = editor.slot(Slot::Helmet).get_untracked();
            assert_eq!(
                (pick.game, pick.item, pick.shader),
                (Game::Destiny1, Some(10), Some(30))
            );
            let saved = editor.payload();
            assert_eq!(saved.slots[&Slot::Helmet].game, Game::Destiny1);
            assert!(editor.shown().contains(&ItemId::new(Game::Destiny1, 30)));

            // Another Destiny 1 helmet keeps the shader; a Destiny 2 one
            // drops it.
            editor.choose(target(Kind::Armor), d1(11));
            assert_eq!(editor.slot(Slot::Helmet).get_untracked().shader, Some(30));
            editor.choose(target(Kind::Armor), Some(ItemId::destiny2(12)));
            let pick = editor.slot(Slot::Helmet).get_untracked();
            assert_eq!(
                (pick.game, pick.item, pick.shader),
                (Game::Destiny2, Some(12), None)
            );

            // The weapon is Destiny 2's alone.
            editor.choose(
                PickerTarget {
                    slot: None,
                    kind: Kind::Shader,
                },
                d1(30),
            );
            assert_eq!(editor.weapon.get_untracked().shader, None);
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
