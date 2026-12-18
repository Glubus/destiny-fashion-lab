//! Cross-item geometry: parts the game draws only while another equipped
//! item broadcasts the object channel their pixel shader reads, discarding
//! every pixel otherwise. Wormgod Strides' calf wraps need Wormgod Caress,
//! Techsec Mask's pieces Techsec Cloak. The TGX files hold the parts but
//! not the rule.
//!
//! The rule comes in a small binary file extracted from the game, keyed by
//! art arrangement pattern hash ([`super::Pattern::hash`]):
//!
//! ```text
//! "D2CP", u32 version (1),
//! u32 count, then per broadcast: u32 pattern, u32 channel,
//! u32 count, then per condition: u32 pattern, u32 start index,
//!     u32 index count, u32 channel
//! ```
//!
//! all little endian. A part reading several channels has a condition per
//! channel and is drawn only with all of them.

use std::collections::HashMap;

use crate::{
    Error,
    io::bytes::{slice, u32_at},
};

const MAGIC: &[u8; 4] = b"D2CP";
const VERSION: u32 = 1;
const BROADCAST_LEN: usize = 8;
const CONDITION_LEN: usize = 16;

/// Art arrangement patterns of the hunter helmets that take the cloak's
/// hood off in game, from the community's list (Couturier, Omnioculus,
/// Unobjective, Blanka, Rat King's Crown, Navigator's Crown, Thy Fearful
/// Symmetry, Chromacloak Visage, Totembreaker's Mask) and the Autonomous
/// Flayer Mask. The game's data holds no flag for it: the helmets' art
/// arrangements are the same as any other helmet's.
const HOOD_REMOVERS: [u32; 20] = [
    3_953_017_944,
    2_817_743_211,
    231_202_382,
    3_570_634_205,
    1_049_966_768,
    2_611_636_131,
    2_147_732_898,
    1_436_193_081,
    1_905_743_940,
    3_642_578_815,
    4_246_051_178,
    2_320_239_905,
    1_769_717_490,
    388_275_593,
    3_688_222_672,
    1_709_579_907,
    535_506_434,
    1_258_503_385,
    1_295_018_021,
    4_180_747_585,
];

/// Height, in meters, above which a part of a hunter's class item is the
/// hood: hooded cloaks reach 1.87 and more, hoodless ones stay under 1.77.
pub const HOOD_TOP: f32 = 1.78;

/// Whether an item drawn with one of `patterns` takes the cloak's hood off.
#[must_use]
pub fn removes_hood(patterns: &[u32]) -> bool {
    patterns
        .iter()
        .any(|pattern| HOOD_REMOVERS.contains(pattern))
}

/// A part of an item drawn with one pattern: its index range in the
/// geometry, as the render metadata gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PartKey {
    /// Hash of the art arrangement pattern the part's geometry belongs to.
    pub pattern: u32,
    /// First index the part draws.
    pub start_index: usize,
    /// Number of indices the part draws.
    pub index_count: usize,
}

/// Which items broadcast which channels, and which parts need them.
#[derive(Debug, Clone, Default)]
pub struct CoopTable {
    broadcasts: HashMap<u32, Vec<u32>>,
    conditions: HashMap<PartKey, Vec<u32>>,
}

impl CoopTable {
    /// Reads a table (see the module docs).
    ///
    /// # Errors
    /// [`Error::Truncated`] when the bytes end early, [`Error::Coop`] for a
    /// bad header.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        if slice(bytes, 0, 4, "coop magic")? != MAGIC {
            return Err(Error::Coop("not a coop table"));
        }
        if u32_at(slice(bytes, 4, 4, "coop version")?, 0) != VERSION {
            return Err(Error::Coop("unknown version"));
        }
        let (broadcast_rows, at) = rows(bytes, 8, BROADCAST_LEN, "coop broadcasts")?;
        let mut broadcasts: HashMap<u32, Vec<u32>> = HashMap::new();
        for row in broadcast_rows.as_chunks::<BROADCAST_LEN>().0 {
            broadcasts
                .entry(u32_at(row, 0))
                .or_default()
                .push(u32_at(row, 4));
        }
        let (condition_rows, _) = rows(bytes, at, CONDITION_LEN, "coop conditions")?;
        let mut conditions: HashMap<PartKey, Vec<u32>> = HashMap::new();
        for row in condition_rows.as_chunks::<CONDITION_LEN>().0 {
            let key = PartKey {
                pattern: u32_at(row, 0),
                start_index: index(u32_at(row, 4))?,
                index_count: index(u32_at(row, 8))?,
            };
            conditions.entry(key).or_default().push(u32_at(row, 12));
        }
        Ok(Self {
            broadcasts,
            conditions,
        })
    }

    /// The channels an item drawn with pattern `pattern` broadcasts.
    #[must_use]
    pub fn broadcasts(&self, pattern: u32) -> &[u32] {
        self.broadcasts.get(&pattern).map_or(&[], Vec::as_slice)
    }

    /// The channels part `key` is drawn with, all of them; empty for a part
    /// always drawn.
    #[must_use]
    pub fn needs(&self, key: &PartKey) -> &[u32] {
        self.conditions.get(key).map_or(&[], Vec::as_slice)
    }
}

/// The rows of a counted array of `len`-byte rows at `at`, and the offset
/// right after them.
fn rows<'a>(
    bytes: &'a [u8],
    at: usize,
    len: usize,
    what: &'static str,
) -> Result<(&'a [u8], usize), Error> {
    let count = u32_at(slice(bytes, at, 4, what)?, 0);
    let size = index(count)?
        .checked_mul(len)
        .ok_or(Error::Coop("row count overflows"))?;
    let start = at + 4;
    Ok((slice(bytes, start, size, what)?, start + size))
}

fn index(value: u32) -> Result<usize, Error> {
    usize::try_from(value).map_err(|_| Error::Coop("value does not fit an index"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(broadcasts: &[[u32; 2]], conditions: &[[u32; 4]]) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend(VERSION.to_le_bytes());
        out.extend(u32::try_from(broadcasts.len()).unwrap().to_le_bytes());
        out.extend(broadcasts.iter().flatten().flat_map(|v| v.to_le_bytes()));
        out.extend(u32::try_from(conditions.len()).unwrap().to_le_bytes());
        out.extend(conditions.iter().flatten().flat_map(|v| v.to_le_bytes()));
        out
    }

    #[test]
    fn a_part_needs_every_channel_it_reads() {
        let bytes = table(
            &[[7, 0xc9ad_2b80]],
            &[[3, 6947, 1383, 1], [3, 6947, 1383, 2]],
        );
        let coop = CoopTable::parse(&bytes).unwrap();
        assert_eq!(coop.broadcasts(7), [0xc9ad_2b80]);
        assert!(coop.broadcasts(3).is_empty());
        let key = PartKey {
            pattern: 3,
            start_index: 6947,
            index_count: 1383,
        };
        assert_eq!(coop.needs(&key), [1, 2]);
        assert!(
            coop.needs(&PartKey {
                start_index: 0,
                ..key
            })
            .is_empty()
        );
    }

    #[test]
    fn rejects_truncated_and_foreign_tables() {
        let bytes = table(&[[7, 1]], &[[3, 0, 6, 1]]);
        assert!(matches!(
            CoopTable::parse(&bytes[..bytes.len() - 1]),
            Err(Error::Truncated { .. })
        ));
        assert!(matches!(
            CoopTable::parse(b"D2DA\x01\0\0\0"),
            Err(Error::Coop(_))
        ));
    }

    #[test]
    fn a_helmet_of_the_list_takes_the_hood_off() {
        // Couturier Mask's pattern, then a pattern of any other helmet.
        assert!(removes_hood(&[3_953_017_944]));
        assert!(removes_hood(&[1, 4_180_747_585]));
        assert!(!removes_hood(&[1_912_138_924, 7]));
        assert!(!removes_hood(&[]));
    }
}
