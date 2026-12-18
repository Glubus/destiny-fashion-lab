//! The operations of TFX programs: their opcodes and stack effects.

/// The operations of the programs, by opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Op {
    Add,
    Subtract,
    Multiply,
    Divide,
    IsZero,
    Min,
    Max,
    LessThan,
    Dot,
    Merge1x3,
    Merge2x2,
    Merge3x1,
    Cubic,
    Lerp,
    LerpSaturated,
    MultiplyAdd,
    Clamp,
    Abs,
    Signum,
    Floor,
    Ceil,
    Round,
    Frac,
    Negate,
    SinRotations,
    CosRotations,
    SinCosRotations,
    Splat,
    Permute(u8),
    Saturate,
    Log2,
    Triangle,
    Jitter,
    Wander,
    Rand,
    PushConstant(u8),
    LerpConstant(u8),
    LerpConstantSaturated(u8),
    Spline4(u8),
    Spline8(u8),
    Spline8Chain(u8),
    Gradient4(u8),
    Gradient8(u8),
    PushExtern {
        extern_id: u8,
        offset: u8,
    },
    PushExternVector {
        extern_id: u8,
    },
    PushFromOutput(u8),
    PopOutput(u8),
    PushTemp(u8),
    PopTemp(u8),
    PushObjectChannel(u32),
    PushGlobalChannel,
    /// Sampler states and texture views: handles, not values. Pushed as
    /// zero and popped into nothing.
    PushHandle,
    PopHandle,
}

impl Op {
    /// The operation at the start of `code`, and its size in bytes.
    pub(super) fn decode(code: &[u8]) -> Option<(Self, usize)> {
        let arg = |i: usize| code.get(i).copied();
        let one = |op| Some((op, 1));
        let two = |op: fn(u8) -> Self| Some((op(arg(1)?), 2));
        match code.first()? {
            0x01 | 0x06 => one(Self::Add),
            0x02 => one(Self::Subtract),
            0x03 | 0x05 => one(Self::Multiply),
            0x04 => one(Self::Divide),
            0x07 => one(Self::IsZero),
            0x08 => one(Self::Min),
            0x09 => one(Self::Max),
            0x0a => one(Self::LessThan),
            0x0b => one(Self::Dot),
            0x0c => one(Self::Merge1x3),
            0x0d => one(Self::Merge2x2),
            0x0e => one(Self::Merge3x1),
            0x0f => one(Self::Cubic),
            0x13 => one(Self::Lerp),
            0x14 => one(Self::LerpSaturated),
            0x15 => one(Self::MultiplyAdd),
            0x16 => one(Self::Clamp),
            0x18 => one(Self::Abs),
            0x19 => one(Self::Signum),
            0x1a => one(Self::Floor),
            0x1b => one(Self::Ceil),
            0x1c => one(Self::Round),
            0x1d => one(Self::Frac),
            0x20 => one(Self::Negate),
            0x21 => one(Self::SinRotations),
            0x22 => one(Self::CosRotations),
            0x23 => one(Self::SinCosRotations),
            0x28 => one(Self::Splat),
            0x29 => two(Self::Permute),
            0x2a => one(Self::Saturate),
            0x2c => one(Self::Log2),
            0x2e => one(Self::Triangle),
            0x2f => one(Self::Jitter),
            0x30 => one(Self::Wander),
            0x31 => one(Self::Rand),
            0x42 => two(Self::PushConstant),
            0x43 => two(Self::LerpConstant),
            0x44 => two(Self::LerpConstantSaturated),
            0x45 => two(Self::Spline4),
            0x46 => two(Self::Spline8),
            0x47 => two(Self::Spline8Chain),
            0x48 => two(Self::Gradient4),
            0x49 => two(Self::Gradient8),
            0x4a => Some((
                Self::PushExtern {
                    extern_id: arg(1)?,
                    offset: arg(2)?,
                },
                3,
            )),
            0x4b => Some((Self::PushExternVector { extern_id: arg(1)? }, 3)),
            0x4d => Some((Self::PushHandle, 3)),
            0x51 => two(Self::PushFromOutput),
            0x52 => two(Self::PopOutput),
            0x54 => two(Self::PushTemp),
            0x55 => two(Self::PopTemp),
            0x56 | 0x58 => Some((Self::PopHandle, 2)),
            0x5b => Some((Self::PushHandle, 2)),
            0x5c => {
                let channel = code.get(1..5)?;
                Some((
                    Self::PushObjectChannel(u32::from_be_bytes([
                        channel[0], channel[1], channel[2], channel[3],
                    ])),
                    5,
                ))
            }
            0x5d => Some((Self::PushGlobalChannel, 2)),
            _ => None,
        }
    }

    /// Values taken off the stack and put back on.
    pub(super) const fn stack_effect(self) -> (usize, usize) {
        match self {
            Self::Add
            | Self::Subtract
            | Self::Multiply
            | Self::Divide
            | Self::Min
            | Self::Max
            | Self::LessThan
            | Self::Dot
            | Self::Merge1x3
            | Self::Merge2x2
            | Self::Merge3x1
            | Self::Cubic
            | Self::Spline8Chain(_) => (2, 1),
            Self::Lerp | Self::LerpSaturated | Self::MultiplyAdd | Self::Clamp => (3, 1),
            Self::PushConstant(_)
            | Self::PushExtern { .. }
            | Self::PushExternVector { .. }
            | Self::PushFromOutput(_)
            | Self::PushTemp(_)
            | Self::PushObjectChannel(_)
            | Self::PushGlobalChannel
            | Self::PushHandle => (0, 1),
            Self::PopOutput(_) | Self::PopTemp(_) | Self::PopHandle => (1, 0),
            _ => (1, 1),
        }
    }

    /// The constants read, as a range start and length.
    pub(super) const fn constants(self) -> Option<(u8, u8)> {
        match self {
            Self::PushConstant(k) => Some((k, 1)),
            Self::LerpConstant(k) | Self::LerpConstantSaturated(k) => Some((k, 2)),
            Self::Spline4(k) => Some((k, 5)),
            Self::Gradient4(k) => Some((k, 6)),
            Self::Spline8(k) | Self::Spline8Chain(k) => Some((k, 10)),
            Self::Gradient8(k) => Some((k, 11)),
            _ => None,
        }
    }
}
