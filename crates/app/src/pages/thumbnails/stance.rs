use super::cache::outfit_hash;
use crate::{core::motion::Animation, core::outfit::Payload, core::pose::Preset};

/// How the guardian stands in a render.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stance {
    /// The outfit's own pose.
    Own,
    Preset(Preset),
    /// A frame of an emote, as a share of the clip's duration. The weapon
    /// is not held.
    Emote(Animation, f32),
}

#[cfg(any(feature = "hydrate", test))]
impl Stance {
    pub(super) fn holds_weapon(self) -> bool {
        !matches!(self, Self::Emote(..))
    }
}

impl Stance {
    /// What names the stance in an address (`/editor?stance=`): the preset's
    /// key or the emote's id; `None` for the outfit's own pose, which the
    /// editor has from the outfit.
    #[must_use]
    pub fn token(self) -> Option<&'static str> {
        match self {
            Self::Own => None,
            Self::Preset(preset) => Some(preset.key()),
            Self::Emote(animation, _) => Some(animation.id()),
        }
    }

    /// The stance a [`token`](Self::token) names, `None` for any other word.
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        PRESETS
            .into_iter()
            .find(|preset| preset.key() == token)
            .map(Self::Preset)
            .or_else(|| Animation::find(token).map(|a| Self::Emote(a, OWN_ANIMATION_SHARE)))
    }
}

/// The token of the stance `payload`'s portrait stands in, for the card's
/// link: the editor opens the outfit in that stance.
#[must_use]
pub fn stance_token(payload: &Payload) -> Option<&'static str> {
    stance_of(payload).token()
}

/// The static stances in the draw.
const PRESETS: [Preset; 4] = [
    Preset::Presenting,
    Preset::HandOnHip,
    Preset::CrossedLegs,
    Preset::Relaxed,
];

/// Emotes and the share of their clip that shows the guardian well (the
/// frames picked for the Pose tab's figures).
const EMOTES: [(&str, f32); 10] = [
    ("wave", 2.0 / 6.0),
    ("thumbs_up", 3.0 / 6.0),
    ("cheer", 1.0 / 6.0),
    ("praise", 3.0 / 6.0),
    ("jazz_hands", 4.0 / 6.0),
    ("shrug", 2.0 / 6.0),
    ("dance", 2.0 / 6.0),
    ("mix_it_up", 1.0 / 6.0),
    ("kick_dance", 1.0 / 6.0),
    ("toe_tap", 2.0 / 6.0),
];

/// Where an outfit's own animation is caught.
const OWN_ANIMATION_SHARE: f32 = 0.4;

/// The stance of `payload`'s portrait: its own animation or pose when it
/// has one, else one of the draw, fixed by the outfit's hash (so a loadout
/// always stands the same, and loadouts differ).
pub(super) fn stance_of(payload: &Payload) -> Stance {
    stance_for(payload, outfit_hash(payload))
}

fn stance_for(payload: &Payload, hash: u64) -> Stance {
    if let Some(animation) = payload.animation.as_deref().and_then(Animation::find) {
        return Stance::Emote(animation, OWN_ANIMATION_SHARE);
    }
    if payload.pose.is_some() {
        return Stance::Own;
    }
    let total = (PRESETS.len() + EMOTES.len()) as u64;
    let pick = ((hash ^ (hash >> 32)) % total) as usize;
    match pick.checked_sub(PRESETS.len()) {
        None => Stance::Preset(PRESETS[pick]),
        Some(emote) => {
            let (id, share) = EMOTES[emote];
            Animation::find(id).map_or(Stance::Preset(Preset::SHOWCASE), |animation| {
                Stance::Emote(animation, share)
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::thumbnails::fixtures::{BASE, outfit, outfits};

    #[test]
    fn every_listed_emote_exists() {
        for (id, share) in EMOTES {
            assert!(Animation::find(id).is_some(), "{id}");
            assert!((0.0..1.0).contains(&share), "{id}");
        }
    }

    #[test]
    fn a_stance_survives_the_trip_through_the_address() {
        let mut stances: Vec<Stance> = PRESETS.map(Stance::Preset).to_vec();
        stances.extend(EMOTES.iter().map(|(id, _)| {
            Stance::Emote(Animation::find(id).expect("listed"), OWN_ANIMATION_SHARE)
        }));
        for stance in stances {
            let token = stance.token().expect("a drawn stance has a token");
            assert_eq!(Stance::from_token(token), Some(stance), "{token}");
        }
        // The card's link carries the token of the portrait it shows.
        for outfit in outfits(60) {
            let token = stance_token(&outfit).expect("drawn");
            let back = Stance::from_token(token).expect("known");
            assert_eq!(back.token(), Some(token));
            assert_eq!(
                matches!(back, Stance::Emote(..)),
                !stance_of(&outfit).holds_weapon()
            );
        }
        assert_eq!(Stance::Own.token(), None);
        assert_eq!(Stance::from_token("reset"), None);
        assert_eq!(Stance::from_token("nope"), None);
    }

    #[test]
    fn a_loadout_always_stands_the_same() {
        let outfit = outfit(BASE);
        assert_eq!(stance_of(&outfit), stance_of(&outfit.clone()));
    }

    #[test]
    fn loadouts_are_spread_over_every_stance() {
        let mut seen = Vec::new();
        for outfit in outfits(400) {
            let stance = stance_of(&outfit);
            if !seen.contains(&stance) {
                seen.push(stance);
            }
        }
        let listed = PRESETS.len() + EMOTES.len();
        assert_eq!(seen.len(), listed, "{seen:?}");
        // The weapon is held in a preset only.
        let held = seen.iter().filter(|stance| stance.holds_weapon()).count();
        assert_eq!(held, PRESETS.len());
    }

    #[test]
    fn the_outfits_own_pose_or_animation_wins() {
        let posed =
            outfit(r#"{"v":1,"class":"titan","body":"male","slots":{},"pose":{"spine":[0,0,5]}}"#);
        assert_eq!(stance_of(&posed), Stance::Own);
        let animated = outfit(
            r#"{"v":1,"class":"titan","body":"male","slots":{},"pose":{"spine":[0,0,5]},"animation":"wave"}"#,
        );
        let wave = Animation::find("wave").expect("wave");
        assert_eq!(
            stance_of(&animated),
            Stance::Emote(wave, OWN_ANIMATION_SHARE)
        );
        // An animation this site does not know is no animation.
        let unknown =
            outfit(r#"{"v":1,"class":"titan","body":"male","slots":{},"animation":"nope"}"#);
        assert_eq!(
            stance_of(&unknown),
            stance_for(&unknown, outfit_hash(&unknown))
        );
        assert_ne!(stance_of(&unknown), Stance::Own);
    }
}
