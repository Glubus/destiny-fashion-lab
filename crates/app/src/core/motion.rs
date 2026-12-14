//! Animations: every emote of the Destiny 1 guardian (motion capture on
//! the player skeleton, the 72 `destiny_player_animation_*` clips the D1
//! manifest lists), looping on the model in the viewer. Each has a stable
//! id, saved with the outfit (the server knows the same list), and the name
//! of the clip file on Bungie's CDN.

use crate::core::glyphs::{self, Glyph};

/// An animation of the Pose tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Animation {
    id: &'static str,
    label: &'static str,
    /// `destiny_player_animation_<clip>.js`.
    clip: &'static str,
    dance: bool,
}

const fn emote(id: &'static str, label: &'static str, clip: &'static str) -> Animation {
    Animation {
        id,
        label,
        clip,
        dance: false,
    }
}

const fn dance(id: &'static str, label: &'static str, clip: &'static str) -> Animation {
    Animation {
        id,
        label,
        clip,
        dance: true,
    }
}

impl Animation {
    /// Gestures first, then dances, each in the Pose tab's order. The ids
    /// of the first twelve predate the others' (`clip` without `emote_`).
    pub const ALL: [Self; 72] = [
        emote("wave", "Wave", "emote_victory_wave"),
        emote("thumbs_up", "Thumbs up", "emote_thumbs_up"),
        emote("clap", "Clap", "emote_clap"),
        emote("shrug", "Shrug", "emote_i_dont_know"),
        emote("bow", "Bow", "bow"),
        emote("cheer", "Cheer", "victory_cheer"),
        emote("praise", "Praise", "emote_praise_the_light"),
        emote("jazz_hands", "Jazz hands", "emote_jazz_hands"),
        emote("air_guitar", "Air guitar", "emote_air_guitar"),
        emote("amazed", "Amazed", "emote_amazed"),
        emote("boo", "Boo", "boo"),
        emote("booya", "Booya", "booya"),
        emote("bow_down", "Bow down", "emote_bow_down"),
        emote("boxing", "Boxing", "emote_boxing"),
        emote("bring_it", "Bring it", "bring_it"),
        emote("bye_bye", "Bye bye", "emote_bye_bye"),
        emote("charmed", "Charmed", "emote_charmed"),
        emote("coin_flip", "Coin flip", "emote_flip_coin"),
        emote("come_at_me", "Come at me", "come_at_me"),
        emote("congrats", "Congrats", "congrats"),
        emote("cower", "Cower", "cower"),
        emote("crane_kick", "Crane kick", "emote_crane_kick"),
        emote("do_it", "Do it", "emote_do_it"),
        emote("facepalm", "Facepalm", "emote_facepalm"),
        emote("finger_wag", "Finger wag", "emote_finger_wag"),
        emote("fist_bump", "Fist bump", "emote_fist_bump"),
        emote("frustrated", "Frustrated", "emote_frustrated"),
        emote("home_run", "Home run", "baseball_swing"),
        emote("howl", "Howl", "emote_howl"),
        emote("jump_shot", "Jump shot", "emote_jump_shot"),
        emote("kiss", "Kiss", "kiss"),
        emote("laugh", "Laugh", "emote_laugh"),
        emote("no_you_didnt", "No you didn't", "emote_no_you_didnt"),
        emote("oh_please", "Oh please", "oh_please"),
        emote("pew_pew", "Pew pew", "emote_pew_pew"),
        emote("possessed", "Possessed", "emote_possessed"),
        emote("praise_the_gun", "Praise the gun", "emote_praise_the_gun"),
        emote("pumped_up", "Pumped up", "pumped_up"),
        emote("rude_taunt", "Rude taunt", "emote_rude_taunt"),
        emote("sad", "Sad", "emote_sad"),
        emote("safe", "Safe", "baseball_safe"),
        emote("scheme", "Scheme", "scheme"),
        emote("score", "Score", "emote_score"),
        emote(
            "secret_greeting",
            "Secret greeting",
            "emote_secret_greeting",
        ),
        emote("shiver", "Shiver", "emote_taken_shiver"),
        emote("slow_clap", "Slow clap", "slow_clap"),
        emote("sneeze", "Sneeze", "emote_graceful_sneeze"),
        emote("sorrow", "Sorrow", "sorrow"),
        emote("sumo", "Sumo", "emote_sumo"),
        emote("tantrum", "Tantrum", "tantrum"),
        emote("taunting_wave", "Taunting wave", "emote_waving_taunt"),
        emote("throat_slit", "Throat slit", "throat_slit"),
        emote("thumbs_down", "Thumbs down", "emote_thumbs_down"),
        emote("winded", "Winded", "emote_winded"),
        emote("yawn", "Yawn", "emote_yawn"),
        dance("dance", "Dance", "enthusiastic_dance"),
        dance("mix_it_up", "Mix it up", "emote_mix_it_up"),
        dance("kick_dance", "Kick dance", "emote_kicks_dance"),
        dance("toe_tap", "Toe tap", "emote_toe_tap"),
        dance("awkward_dance", "Awkward", "emote_awkward_dance"),
        dance("challenge_dance", "Challenge", "emote_challenge_dance"),
        dance("club_dance", "Club", "emote_club_dance"),
        dance(
            "instructional_dance",
            "Instructional",
            "emote_instructional_dance",
        ),
        dance("jump_on_it", "Jump on it", "emote_jump_on_it"),
        dance("leg_dance", "Leg", "emote_leg_dance"),
        dance("monster_dance", "Monster", "monster_dance"),
        dance("strange_dance", "Strange", "emote_strange_dance"),
        dance("suave_dance", "Suave", "emote_suave_dance"),
        dance("thunder_dance", "Thunder", "emote_thunder_dance"),
        dance("tiny_dance", "Tiny", "emote_tiny_dance"),
        dance("trotting_dance", "Trotting", "emote_trotting_dance"),
        dance("zombie_dance", "Zombie", "zombie_dance"),
    ];

    /// The animation saved as `id`.
    #[must_use]
    pub fn find(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|animation| animation.id == id)
    }

    /// The name it is saved under.
    #[must_use]
    pub fn id(self) -> &'static str {
        self.id
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        self.label
    }

    /// The clip's name on the CDN, without the file's prefix and extension.
    #[must_use]
    pub fn clip(self) -> &'static str {
        self.clip
    }

    /// Listed with the dances rather than the gestures.
    #[must_use]
    pub fn is_dance(self) -> bool {
        self.dance
    }

    /// The figure drawn on its tile.
    #[must_use]
    pub fn glyph(self) -> Glyph {
        glyphs::of(self.id)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::core::pose::Preset;

    #[test]
    fn every_animation_and_pose_has_a_figure() {
        let figured: HashSet<_> = glyphs::keys().collect();
        let keys = Animation::ALL
            .map(Animation::id)
            .into_iter()
            .chain(Preset::ALL.map(Preset::key));
        for key in keys {
            assert!(figured.contains(key), "no figure for {key}");
        }
        assert_eq!(
            figured.len(),
            Animation::ALL.len() + Preset::ALL.len(),
            "a figure no tile draws"
        );
    }

    #[test]
    fn ids_are_unique_and_found_again() {
        let ids: HashSet<_> = Animation::ALL.map(Animation::id).into_iter().collect();
        assert_eq!(ids.len(), Animation::ALL.len());
        for animation in Animation::ALL {
            assert_eq!(Animation::find(animation.id()), Some(animation));
        }
        assert_eq!(Animation::find("moonwalk"), None);
        let clips: HashSet<_> = Animation::ALL.map(Animation::clip).into_iter().collect();
        assert_eq!(clips.len(), Animation::ALL.len(), "a clip listed twice");
    }
}
