//! Scalar types of vertex attributes (port of `getDataTypeAndCount`,
//! `dataTypeByteSize` and `normalize`).

/// The scalar type of a vertex attribute component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ValueType {
    Byte,
    UByte,
    Short,
    UShort,
    Int,
    UInt,
    Float,
}

impl ValueType {
    /// Type name prefixes, in the original's order.
    const PREFIXES: [(&str, Self); 7] = [
        ("byte", Self::Byte),
        ("ubyte", Self::UByte),
        ("short", Self::Short),
        ("ushort", Self::UShort),
        ("int", Self::Int),
        ("uint", Self::UInt),
        ("float", Self::Float),
    ];

    /// Parses `<type><count>`: `short4`, `ubyte4`, `float3`…
    pub(super) fn parse_with_count(name: &str) -> Option<(Self, usize)> {
        Self::PREFIXES.iter().find_map(|&(prefix, ty)| {
            let count = name.strip_prefix(prefix)?.parse().ok()?;
            Some((ty, count))
        })
    }

    /// Bytes per component.
    #[inline]
    pub(super) const fn size(self) -> usize {
        match self {
            Self::Byte | Self::UByte => 1,
            Self::Short | Self::UShort => 2,
            Self::Int | Self::UInt | Self::Float => 4,
        }
    }

    /// Reads one little-endian component.
    ///
    /// # Panics
    /// When `bytes` is shorter than [`Self::size`].
    #[inline]
    pub(super) fn read(self, bytes: &[u8]) -> f64 {
        let word = || *bytes.first_chunk::<4>().expect("4-byte component");
        match self {
            Self::Byte => f64::from(i8::from_le_bytes([bytes[0]])),
            Self::UByte => f64::from(bytes[0]),
            Self::Short => f64::from(i16::from_le_bytes([bytes[0], bytes[1]])),
            Self::UShort => f64::from(u16::from_le_bytes([bytes[0], bytes[1]])),
            Self::Int => f64::from(i32::from_le_bytes(word())),
            Self::UInt => f64::from(u32::from_le_bytes(word())),
            Self::Float => f64::from(f32::from_le_bytes(word())),
        }
    }

    /// Maps a normalized integer to `[-1, 1]` (signed) or `[0, 1]`
    /// (unsigned). See <https://www.khronos.org/opengl/wiki/Normalized_Integer>.
    #[inline]
    pub(super) fn normalize(self, value: f64) -> f64 {
        match self {
            Self::Byte => (value / f64::from(i8::MAX)).max(-1.0),
            Self::Short => (value / f64::from(i16::MAX)).max(-1.0),
            Self::Int => (value / f64::from(i32::MAX)).max(-1.0),
            Self::UByte => value / f64::from(u8::MAX),
            Self::UShort => value / f64::from(u16::MAX),
            Self::UInt => value / f64::from(u32::MAX),
            Self::Float => value,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_attribute_types_in_original_order() {
        let cases = [
            ("ubyte4", Some((ValueType::UByte, 4))),
            ("short2", Some((ValueType::Short, 2))),
            ("ushort4", Some((ValueType::UShort, 4))),
            ("uint1", Some((ValueType::UInt, 1))),
            ("float4", Some((ValueType::Float, 4))),
            ("half2", None),
        ];
        for (name, want) in cases {
            assert_eq!(ValueType::parse_with_count(name), want, "{name}");
        }
    }

    #[test]
    fn normalizes_like_opengl() {
        assert_eq!(ValueType::Short.normalize(-32768.0), -1.0);
        assert_eq!(ValueType::Short.normalize(32767.0), 1.0);
        assert_eq!(ValueType::UByte.normalize(255.0), 1.0);
        assert_eq!(ValueType::Byte.normalize(-128.0), -1.0);
    }

    #[test]
    fn reads_little_endian_components() {
        assert_eq!(ValueType::Short.read(&(-2_i16).to_le_bytes()), -2.0);
        assert_eq!(ValueType::UInt.read(&7_u32.to_le_bytes()), 7.0);
        assert_eq!(ValueType::Float.read(&1.5_f32.to_le_bytes()), 1.5);
    }
}
