//! Animated dyes: the TFX bytecode the game runs every frame to rewrite a
//! dye's material properties (Photo Finish's color-cycling glow, scrolling
//! details, pulsing tints). The TGX gear files keep only a frozen frame of
//! them, zeroing what moves.
//!
//! A table of programs, by dye investment hash (`Dye::investment_hash`, the
//! item definitions' `dyeHash`), comes in a small binary file extracted from
//! the game:
//!
//! ```text
//! "D2DA", u32 version (1), u32 count, then per dye:
//!     u32 investment hash, u16 code length, u16 constant count,
//!     code bytes, constants (4 × f32 each)
//! ```
//!
//! all little endian. Every program is checked when the table is read, so
//! running one cannot fail.

use std::collections::HashMap;

use super::MaterialProperties;
use crate::Error;
use crate::material::tfx::{Host, Program, V4};

const MAGIC: &[u8; 4] = b"D2DA";
const VERSION: u32 = 1;

/// The animated dyes, by dye investment hash.
#[derive(Debug, Clone, Default)]
pub struct DyeAnimations {
    programs: HashMap<u32, DyeProgram>,
}

impl DyeAnimations {
    /// Reads a table of programs (see the module docs).
    ///
    /// # Errors
    /// [`Error::Truncated`] when the bytes end early, [`Error::DyeAnimation`]
    /// for a bad header or a program the VM cannot run.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let mut r = Reader { bytes, at: 0 };
        if r.take(4, "dye animation magic")? != MAGIC {
            return Err(Error::DyeAnimation("not a dye animation table"));
        }
        if r.u32()? != VERSION {
            return Err(Error::DyeAnimation("unknown version"));
        }
        let count = r.u32()?;
        let mut programs = HashMap::with_capacity(count as usize);
        for _ in 0..count {
            let hash = r.u32()?;
            let code_len = usize::from(r.u16()?);
            let constant_count = usize::from(r.u16()?);
            let code = r.take(code_len, "dye program code")?.into();
            let constants = r
                .take(constant_count * 16, "dye program constants")?
                .as_chunks::<16>()
                .0
                .iter()
                .map(|c| {
                    let f = |i: usize| f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]);
                    [f(0), f(4), f(8), f(12)]
                })
                .collect();
            let program = Program::new(code, constants).map_err(Error::DyeAnimation)?;
            programs.insert(hash, DyeProgram(program));
        }
        Ok(Self { programs })
    }

    /// The program of the dye of investment hash `hash`, when it moves.
    #[must_use]
    pub fn get(&self, hash: u32) -> Option<&DyeProgram> {
        self.programs.get(&hash)
    }

    /// The investment hashes of the animated dyes, in no order.
    pub fn hashes(&self) -> impl Iterator<Item = u32> + '_ {
        self.programs.keys().copied()
    }

    /// Number of animated dyes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.programs.len()
    }

    /// Whether no dye moves.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.programs.is_empty()
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize, what: &'static str) -> Result<&'a [u8], Error> {
        let slice = self
            .bytes
            .get(self.at..self.at + len)
            .ok_or(Error::Truncated {
                what,
                offset: self.at,
                len: self.bytes.len(),
            })?;
        self.at += len;
        Ok(slice)
    }

    fn u16(&mut self) -> Result<u16, Error> {
        let b = self.take(2, "dye animation field")?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, Error> {
        let b = self.take(4, "dye animation field")?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

/// The bytecode of one dye and its constants.
#[derive(Debug, Clone)]
pub struct DyeProgram(Program);

impl DyeProgram {
    /// Runs the program at `time` seconds of game time over `properties`,
    /// overwriting the ones it animates.
    pub fn run(&self, time: f32, properties: &mut MaterialProperties) {
        self.0.run(&mut DyeHost { time, properties });
    }
}

/// A dye program's view of the game: its outputs are the dye's material
/// properties, and every channel it reads is zero.
struct DyeHost<'a> {
    time: f32,
    properties: &'a mut MaterialProperties,
}

impl Host for DyeHost<'_> {
    fn time(&self) -> f32 {
        self.time
    }

    fn object_channel(&self, _channel: u32) -> V4 {
        [0.0; 4]
    }

    fn output(&mut self, slot: u8, value: V4) {
        if let Some(out) = self.properties.slot_mut(slot) {
            *out = value;
        }
    }

    fn read_output(&self, slot: u8) -> V4 {
        self.properties.slot(slot).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(code: &[u8], constants: &[V4]) -> Vec<u8> {
        let mut bytes = b"D2DA".to_vec();
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend(7_u32.to_le_bytes());
        bytes.extend(u16::try_from(code.len()).unwrap().to_le_bytes());
        bytes.extend(u16::try_from(constants.len()).unwrap().to_le_bytes());
        bytes.extend(code);
        bytes.extend(constants.iter().flatten().flat_map(|f| f.to_le_bytes()));
        bytes
    }

    #[test]
    fn a_program_animates_the_emissive_color_over_time() {
        // emissive = gradient4(frac(time * 0.5)), red to blue over the
        // first half, then to green.
        let code = [
            0x4a, 0x01, 0x00, 0x42, 0x00, 0x03, 0x1d, 0x48, 0x01, 0x52, 0x04,
        ];
        let constants = [
            [0.5; 4],
            [1.0, 0.0, 0.0, 1.0],
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [1.0, -1.0, 0.0, 0.0],
            [0.0; 4],
            [0.0, 0.5, 1.0, 1.0],
        ];
        let animations = DyeAnimations::parse(&table(&code, &constants)).unwrap();
        let program = animations.get(7).unwrap();
        let emissive = |time| {
            let mut properties = MaterialProperties::default();
            program.run(time, &mut properties);
            properties.primary_emissive_tint_color_and_intensity_bias
        };
        assert_eq!(emissive(0.0), [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(emissive(0.5), [0.5, 0.0, 0.5, 1.0]);
        assert_eq!(emissive(1.0), [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(emissive(1.5), [0.0, 0.5, 0.5, 1.0]);
    }

    #[test]
    fn programs_the_vm_cannot_run_are_refused() {
        let unknown = table(&[0x50], &[]);
        let missing_constant = table(&[0x42, 0x02, 0x52, 0x04], &[[0.0; 4]]);
        let underflow = table(&[0x01, 0x52, 0x04], &[]);
        let other_extern = table(&[0x4a, 0x02, 0x00, 0x52, 0x04], &[]);
        for bytes in [unknown, missing_constant, underflow, other_extern] {
            assert!(matches!(
                DyeAnimations::parse(&bytes),
                Err(Error::DyeAnimation(_))
            ));
        }
        let truncated = table(&[0x42, 0x00], &[[0.0; 4]]);
        assert!(matches!(
            DyeAnimations::parse(&truncated[..truncated.len() - 4]),
            Err(Error::Truncated { .. })
        ));
    }
}
