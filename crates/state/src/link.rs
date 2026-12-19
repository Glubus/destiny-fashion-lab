//! The share link of an outfit that is not stored: the outfit itself, in a
//! compact binary form, as unpadded base64url. A signed-out visitor shares
//! `/look/{link}`; the server decodes it, checks it against the catalog and
//! renders the editor from it, writing nothing down.
//!
//! Layout (varints are LEB128, optional hashes are `hash + 1` with `0` for
//! none, angles are hundredths of a degree, zigzag):
//!
//! ```text
//! version(1) flags slot-mask [d1-mask] { item ornament? shader? }* [weapon shader?] [pose] [animation]
//! ```
//!
//! `d1-mask`, there with its flag only, marks the slots whose piece is of
//! Destiny 1; the others are Destiny 2's, as in every link from before it.

use std::collections::BTreeMap;

use dfl_types::game::Game;
use dfl_types::outfit::{Body, Class, Payload, Piece, Slot, WeaponPiece};
use dfl_types::pose::PoseAngles;

/// Longest encoded link the server reads, in characters.
pub const MAX_LEN: usize = 4096;
/// Format version of the encoding, its first byte.
const VERSION: u8 = 1;
/// Most bones a link's pose may turn (the server's own limit).
const POSE_MAX_BONES: usize = 128;
/// Longest bone name, in bytes (the server's own limit).
const BONE_NAME_MAX: usize = 48;
/// Longest animation id, in bytes.
const ANIMATION_MAX: usize = 32;

const FLAG_FEMALE: u8 = 1 << 2;
const FLAG_WEAPON: u8 = 1 << 3;
const FLAG_POSE: u8 = 1 << 4;
const FLAG_ANIMATION: u8 = 1 << 5;
const FLAG_DESTINY1: u8 = 1 << 6;
/// Bits of the flags byte that mean nothing yet: a link using them is for a
/// newer format.
const FLAGS_UNUSED: u8 = 0x80;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// The link of `payload`: URL-safe characters only.
#[must_use]
pub fn encode(payload: &Payload) -> String {
    let mut out = vec![VERSION];
    let class = Class::ALL
        .iter()
        .position(|class| *class == payload.class)
        .unwrap_or_default();
    let mut flags = u8::try_from(class).unwrap_or_default();
    if payload.body == Body::Female {
        flags |= FLAG_FEMALE;
    }
    if payload.weapon.is_some() {
        flags |= FLAG_WEAPON;
    }
    if payload.pose.is_some() {
        flags |= FLAG_POSE;
    }
    if payload.animation.is_some() {
        flags |= FLAG_ANIMATION;
    }
    let mask_of = |game: Option<Game>| {
        payload
            .slots
            .iter()
            .filter(|(_, piece)| game.is_none_or(|game| piece.game == game))
            .fold(0u8, |mask, (slot, _)| mask | (1 << slot.index()))
    };
    let destiny1 = mask_of(Some(Game::Destiny1));
    if destiny1 != 0 {
        flags |= FLAG_DESTINY1;
    }
    out.push(flags);
    out.push(mask_of(None));
    if destiny1 != 0 {
        out.push(destiny1);
    }
    // `slots` is ordered like `Slot::ALL`, the order the mask is read in.
    for piece in payload.slots.values() {
        put_varint(&mut out, u64::from(piece.item));
        put_optional(&mut out, piece.ornament);
        put_optional(&mut out, piece.shader);
    }
    if let Some(weapon) = &payload.weapon {
        put_varint(&mut out, u64::from(weapon.item));
        put_optional(&mut out, weapon.shader);
    }
    if let Some(pose) = &payload.pose {
        let bones: Vec<_> = pose.bones().collect();
        put_varint(&mut out, bones.len() as u64);
        for (bone, angles) in bones {
            put_bytes(&mut out, bone.as_bytes());
            for angle in angles {
                put_varint(&mut out, zigzag(hundredths(angle)));
            }
        }
    }
    if let Some(animation) = &payload.animation {
        put_bytes(&mut out, animation.as_bytes());
    }
    base64url(&out)
}

/// The outfit a link stands for; `None` when it is too long, not a link of
/// this format, cut short or carries more than it should. It is only
/// well-formed: the catalog still has to vouch for the items.
#[must_use]
pub fn decode(link: &str) -> Option<Payload> {
    if link.len() > MAX_LEN {
        return None;
    }
    let bytes = unbase64url(link)?;
    let mut reader = Reader { bytes: &bytes };
    if reader.byte()? != VERSION {
        return None;
    }
    let flags = reader.byte()?;
    if flags & FLAGS_UNUSED != 0 {
        return None;
    }
    let class = *Class::ALL.get(usize::from(flags & 0b11))?;
    let body = if flags & FLAG_FEMALE == 0 {
        Body::Male
    } else {
        Body::Female
    };
    let mask = reader.byte()?;
    if mask >> Slot::ALL.len() != 0 {
        return None;
    }
    // Only filled slots, and at least one: else the flag would be off.
    let destiny1 = if flags & FLAG_DESTINY1 == 0 {
        0
    } else {
        let destiny1 = reader.byte()?;
        if destiny1 == 0 || destiny1 & !mask != 0 {
            return None;
        }
        destiny1
    };
    let mut slots = BTreeMap::new();
    for slot in Slot::ALL {
        if mask & (1 << slot.index()) != 0 {
            let game = if destiny1 & (1 << slot.index()) == 0 {
                Game::Destiny2
            } else {
                Game::Destiny1
            };
            let piece = Piece {
                game,
                item: reader.hash()?,
                ornament: reader.optional_hash()?,
                shader: reader.optional_hash()?,
            };
            slots.insert(slot, piece);
        }
    }
    let weapon = if flags & FLAG_WEAPON != 0 {
        Some(WeaponPiece {
            item: reader.hash()?,
            shader: reader.optional_hash()?,
        })
    } else {
        None
    };
    let pose = if flags & FLAG_POSE != 0 {
        let count = usize::try_from(reader.varint()?).ok()?;
        if count > POSE_MAX_BONES {
            return None;
        }
        let mut joints = Vec::with_capacity(count);
        for _ in 0..count {
            let bone = String::from_utf8(reader.bytes(BONE_NAME_MAX)?.to_vec()).ok()?;
            let mut angles = [0.0f32; 3];
            for angle in &mut angles {
                *angle = degrees(unzigzag(reader.varint()?))?;
            }
            joints.push((bone, angles));
        }
        Some(PoseAngles::from_joints(joints))
    } else {
        None
    };
    let animation = if flags & FLAG_ANIMATION != 0 {
        Some(String::from_utf8(reader.bytes(ANIMATION_MAX)?.to_vec()).ok()?)
    } else {
        None
    };
    reader.bytes.is_empty().then_some(Payload {
        v: 1,
        class,
        body,
        slots,
        weapon,
        pose,
        animation,
    })
}

/// Hundredths of a degree, rounded.
fn hundredths(degrees: f32) -> i64 {
    // Saturating: a float this large is refused by the catalog check anyway.
    (f64::from(degrees) * 100.0).round() as i64
}

/// Back to degrees; `None` beyond what a pose may hold at all.
fn degrees(hundredths: i64) -> Option<f32> {
    let limit = 1_000_000;
    (hundredths.abs() <= limit).then(|| hundredths as f32 / 100.0)
}

fn zigzag(value: i64) -> u64 {
    ((value << 1) ^ (value >> 63)) as u64
}

fn unzigzag(value: u64) -> i64 {
    ((value >> 1) as i64) ^ -((value & 1) as i64)
}

fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value & 0x7F) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn put_optional(out: &mut Vec<u8>, hash: Option<u32>) {
    put_varint(out, hash.map_or(0, |hash| u64::from(hash) + 1));
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    put_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Option<u8> {
        let (first, rest) = self.bytes.split_first()?;
        self.bytes = rest;
        Some(*first)
    }

    /// At most ten bytes, the longest a `u64` takes; the last one may only
    /// hold the top bit.
    fn varint(&mut self) -> Option<u64> {
        let mut value = 0u64;
        for index in 0..10 {
            let byte = self.byte()?;
            let bits = u64::from(byte & 0x7F);
            if index == 9 && bits > 1 {
                return None;
            }
            value |= bits << (7 * index);
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    fn hash(&mut self) -> Option<u32> {
        u32::try_from(self.varint()?).ok()
    }

    /// `Some(None)` is an absent hash; `None` is a malformed one.
    fn optional_hash(&mut self) -> Option<Option<u32>> {
        match self.varint()? {
            0 => Some(None),
            value => Some(Some(u32::try_from(value - 1).ok()?)),
        }
    }

    /// A length-prefixed run of at most `max` bytes.
    fn bytes(&mut self, max: usize) -> Option<&'a [u8]> {
        let length = usize::try_from(self.varint()?).ok()?;
        if length > max || length > self.bytes.len() {
            return None;
        }
        let (taken, rest) = self.bytes.split_at(length);
        self.bytes = rest;
        Some(taken)
    }
}

fn base64url(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let mut group = [0u8; 3];
        group[..chunk.len()].copy_from_slice(chunk);
        let bits = (u32::from(group[0]) << 16) | (u32::from(group[1]) << 8) | u32::from(group[2]);
        // 2, 3 or 4 characters for 1, 2 or 3 bytes.
        for index in 0..=chunk.len() {
            let sextet = (bits >> (18 - 6 * index)) & 0x3F;
            out.push(char::from(ALPHABET[sextet as usize]));
        }
    }
    out
}

/// Strict: the alphabet only, no padding, and the unused bits of the last
/// character zero, so that one outfit has one link.
fn unbase64url(text: &str) -> Option<Vec<u8>> {
    if text.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 2);
    let mut bits = 0u32;
    let mut count = 0;
    for byte in text.bytes() {
        let sextet = ALPHABET.iter().position(|&known| known == byte)?;
        bits = (bits << 6) | sextet as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    (bits == 0).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dfl_types::pose::Preset;

    fn full() -> Payload {
        Payload {
            v: 1,
            class: Class::Warlock,
            body: Body::Female,
            slots: BTreeMap::from([
                (
                    Slot::Helmet,
                    Piece {
                        game: Game::Destiny2,
                        item: 4_294_967_295,
                        ornament: Some(0),
                        shader: Some(3),
                    },
                ),
                (
                    Slot::Legs,
                    Piece {
                        game: Game::Destiny1,
                        item: 7,
                        ornament: None,
                        shader: None,
                    },
                ),
                (
                    Slot::ClassItem,
                    Piece {
                        game: Game::Destiny1,
                        item: 9,
                        ornament: None,
                        shader: Some(4_294_967_295),
                    },
                ),
            ]),
            weapon: Some(WeaponPiece {
                item: 3_698_448_090,
                shader: Some(5),
            }),
            pose: Some(PoseAngles::preset(Preset::HandOnHip)),
            animation: Some("wave".to_owned()),
        }
    }

    fn close(a: &PoseAngles, b: &PoseAngles) -> bool {
        a.bones().count() == b.bones().count()
            && a.bones().zip(b.bones()).all(|((name_a, a), (name_b, b))| {
                name_a == name_b && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.0051)
            })
    }

    #[test]
    fn an_outfit_survives_its_link() {
        let payload = full();
        let link = encode(&payload);
        assert!(
            link.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            "{link}"
        );
        let read = decode(&link).expect("decodes");
        assert_eq!(read.slots, payload.slots);
        assert_eq!(read.weapon, payload.weapon);
        assert_eq!(read.animation, payload.animation);
        assert_eq!((read.class, read.body), (payload.class, payload.body));
        assert!(close(
            read.pose.as_ref().expect("pose"),
            payload.pose.as_ref().expect("pose")
        ));
    }

    #[test]
    fn bare_and_every_stance_outfits_fit_the_cap() {
        let bare = Payload {
            v: 1,
            class: Class::Titan,
            body: Body::Male,
            slots: BTreeMap::new(),
            weapon: None,
            pose: None,
            animation: None,
        };
        assert_eq!(decode(&encode(&bare)), Some(bare.clone()));
        for preset in [
            Preset::Reset,
            Preset::Relaxed,
            Preset::HandOnHip,
            Preset::CrossedLegs,
            Preset::Presenting,
        ] {
            let payload = Payload {
                pose: Some(PoseAngles::preset(preset)),
                ..full()
            };
            let link = encode(&payload);
            assert!(link.len() <= MAX_LEN, "{preset:?}: {} chars", link.len());
            assert!(decode(&link).is_some(), "{preset:?}");
        }
    }

    #[test]
    fn what_is_not_a_link_is_refused() {
        let link = encode(&full());
        assert_eq!(decode(""), None);
        assert_eq!(decode("!!!!"), None);
        // Cut short, with something added, or padded.
        assert_eq!(decode(&link[..link.len() - 4]), None);
        assert_eq!(decode(&format!("{link}AAAA")), None);
        assert_eq!(decode(&format!("{link}==")), None);
        // Too long, whatever it holds.
        assert_eq!(decode(&"A".repeat(MAX_LEN + 4)), None);
        // Another version, unknown flags.
        assert_eq!(decode(&base64url(&[2, 0, 0])), None);
        assert_eq!(decode(&base64url(&[1, 0x80, 0])), None);
        // Destiny 1 pieces in no slot, or in an empty one.
        assert_eq!(
            decode(&base64url(&[1, FLAG_DESTINY1, 0b1, 0, 1, 0, 0])),
            None
        );
        assert_eq!(
            decode(&base64url(&[1, FLAG_DESTINY1, 0b1, 0b10, 1, 0, 0])),
            None
        );
        // A class that does not exist.
        assert_eq!(decode(&base64url(&[1, 3, 0])), None);
        // A pose with more bones than a skeleton has.
        let mut huge = vec![1, FLAG_POSE, 0];
        put_varint(&mut huge, 1000);
        assert_eq!(decode(&base64url(&huge)), None);
    }

    #[test]
    fn a_destiny2_outfit_keeps_the_link_it_had() {
        // The link of a helmet (item 7, shader 8) on a male titan, as links
        // were written before Destiny 1 pieces existed.
        let old = "AQABBwAJ";
        let payload = decode(old).expect("an old link");
        assert_eq!(payload.slots[&Slot::Helmet].game, Game::Destiny2);
        assert_eq!(payload.slots[&Slot::Helmet].shader, Some(8));
        assert_eq!(encode(&payload), old);
    }

    #[test]
    fn one_outfit_has_one_link() {
        // The spare bits of the last character are not free to vary: "AA"
        // is the byte 0, "AB" would be the same byte with a stray bit.
        assert_eq!(unbase64url("AA"), Some(vec![0]));
        assert_eq!(unbase64url("AB"), None);
        assert_eq!(unbase64url("A"), None);
        assert_eq!(unbase64url("AAA="), None);
    }
}
