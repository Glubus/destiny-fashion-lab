//! The game's TFX bytecode: the small stack programs it runs every frame to
//! feed shader constants. A dye's program rewrites the dye's material
//! properties ([`crate::DyeProgram`]); a gear material's program fills the
//! constant buffer of its pixel shader ([`crate::Effect`]).
//!
//! [`Program::new`] checks a program once, so running it cannot fail. The
//! values the game supplies come from a [`Host`].

/// A `float4` of the VM.
pub(crate) type V4 = [f32; 4];

const STACK: usize = 32;
const TEMPS: usize = 16;
/// The `Frame` extern: offsets 0 and 1 are the game and render time.
const EXTERN_FRAME: u8 = 1;
/// Frame field at offset 4, defaulting to one half.
const FRAME_HALF: u8 = 4;

/// What a program reads from the game and writes back.
pub(crate) trait Host {
    /// Seconds of game time.
    fn time(&self) -> f32;

    /// The value of object channel `channel` (a label hash).
    fn object_channel(&self, channel: u32) -> V4;

    /// Writes output `slot`.
    fn output(&mut self, slot: u8, value: V4);

    /// The value output `slot` holds.
    fn read_output(&self, slot: u8) -> V4;
}

/// The operations of the programs, by opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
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
    fn decode(code: &[u8]) -> Option<(Self, usize)> {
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
    const fn stack_effect(self) -> (usize, usize) {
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
    const fn constants(self) -> Option<(u8, u8)> {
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

/// A checked program: bytecode and its constants.
#[derive(Debug, Clone)]
pub(crate) struct Program {
    code: Box<[u8]>,
    constants: Box<[V4]>,
}

impl Program {
    /// Checks that every operation is known, reads constants, temporaries
    /// and externs that exist, and keeps the stack in bounds.
    pub(crate) fn new(code: Box<[u8]>, constants: Box<[V4]>) -> Result<Self, &'static str> {
        let mut depth = 0_usize;
        let mut at = 0;
        while at < code.len() {
            let (op, size) = Op::decode(&code[at..]).ok_or("unknown or truncated opcode")?;
            if let Some((start, count)) = op.constants()
                && usize::from(start) + usize::from(count) > constants.len()
            {
                return Err("constant out of range");
            }
            match op {
                Op::PushTemp(slot) | Op::PopTemp(slot) if usize::from(slot) >= TEMPS => {
                    return Err("temporary out of range");
                }
                Op::PushExtern { extern_id, .. } | Op::PushExternVector { extern_id }
                    if extern_id != EXTERN_FRAME =>
                {
                    return Err("extern other than the frame");
                }
                _ => {}
            }
            let (pops, pushes) = op.stack_effect();
            depth = depth.checked_sub(pops).ok_or("stack underflow")? + pushes;
            if depth > STACK {
                return Err("stack overflow");
            }
            at += size;
        }
        Ok(Self { code, constants })
    }

    /// Whether it reads the clock, so that its outputs move with time.
    pub(crate) fn reads_clock(&self) -> bool {
        let mut at = 0;
        while let Some((op, size)) = Op::decode(&self.code[at..]) {
            if let Op::PushExtern { offset: 0 | 1, .. } = op {
                return true;
            }
            at += size;
        }
        false
    }

    /// Runs the program against `host`.
    pub(crate) fn run(&self, host: &mut impl Host) {
        let time = host.time();
        let mut stack = [[0.0; 4]; STACK];
        let mut depth = 0;
        let mut temps = [[0.0; 4]; TEMPS];
        let constant = |k: u8| self.constants[usize::from(k)];
        let constants = |k: u8, n: usize| &self.constants[usize::from(k)..usize::from(k) + n];
        let mut at = 0;
        while let Some((op, size)) = Op::decode(&self.code[at..]) {
            at += size;
            let (pops, pushes) = op.stack_effect();
            let base = depth - pops;
            let args = &stack[base..depth];
            let result = match op {
                Op::Add => zip(args[0], args[1], |a, b| a + b),
                Op::Subtract => zip(args[0], args[1], |a, b| a - b),
                Op::Multiply => zip(args[0], args[1], |a, b| a * b),
                Op::Divide => zip(args[0], args[1], |a, b| {
                    if b.abs() > 1e-19 {
                        a / b
                    } else {
                        a.signum() * f32::INFINITY
                    }
                }),
                Op::IsZero => map(args[0], |a| f32::from(u8::from(a == 0.0))),
                Op::Min => zip(args[0], args[1], f32::min),
                Op::Max => zip(args[0], args[1], f32::max),
                Op::LessThan => zip(args[0], args[1], |a, b| f32::from(u8::from(a < b))),
                Op::Dot => [dot(args[0], args[1]); 4],
                Op::Merge1x3 => [args[0][0], args[1][0], args[1][1], args[1][2]],
                Op::Merge2x2 => [args[0][0], args[0][1], args[1][0], args[1][1]],
                Op::Merge3x1 => [args[0][0], args[0][1], args[0][2], args[1][0]],
                Op::Cubic => {
                    let [c, x] = [args[0], args[1]];
                    map(x, |x| (c[0] * x + c[1]) * x * x + (c[2] * x + c[3]))
                }
                Op::Lerp => lerp(args[0], args[1], args[2]),
                Op::LerpSaturated => map(lerp(args[0], args[1], args[2]), |v| v.max(0.0)),
                Op::MultiplyAdd => {
                    let product = zip(args[0], args[1], |a, b| a * b);
                    zip(product, args[2], |a, b| a + b)
                }
                Op::Clamp => {
                    let lower = zip(args[0], args[2], f32::max);
                    zip(lower, args[1], f32::min)
                }
                Op::Abs => map(args[0], f32::abs),
                Op::Signum => map(args[0], f32::signum),
                Op::Floor => map(args[0], f32::floor),
                Op::Ceil => map(args[0], f32::ceil),
                Op::Round => map(args[0], f32::round),
                Op::Frac => map(args[0], |a| a - a.floor()),
                Op::Negate => map(args[0], |a| -a),
                Op::SinRotations => map(args[0], sin_rotations),
                Op::CosRotations => map(args[0], |a| sin_rotations(a + 0.25)),
                Op::SinCosRotations => {
                    let a = args[0];
                    [
                        sin_rotations(a[0]),
                        sin_rotations(a[1] + 0.25),
                        sin_rotations(a[2]),
                        sin_rotations(a[3] + 0.25),
                    ]
                }
                Op::Splat => [args[0][0]; 4],
                Op::Permute(fields) => {
                    let lane = |shift: u8| args[0][usize::from((fields >> shift) & 3)];
                    [lane(6), lane(4), lane(2), lane(0)]
                }
                Op::Saturate => map(args[0], saturate),
                Op::Log2 => map(args[0], log2_estimate),
                Op::Triangle => map(args[0], |a| (a - a.round()).abs() * 2.0),
                Op::Jitter => [jitter(args[0][0]); 4],
                Op::Wander => [wander(args[0][0]); 4],
                Op::Rand => [rand(args[0][0]); 4],
                Op::PushConstant(k) => constant(k),
                Op::LerpConstant(k) => lerp(constant(k), constant(k + 1), args[0]),
                Op::LerpConstantSaturated(k) => {
                    lerp(constant(k), constant(k + 1), map(args[0], saturate))
                }
                Op::Spline4(k) => {
                    let c = constants(k, 5);
                    [spline(args[0], &c[..4], c[4]); 4]
                }
                Op::Spline8(k) => {
                    let c = constants(k, 10);
                    let x = args[0];
                    let low = spline(x, &c[..4], c[8]);
                    [spline8_high(x, c).unwrap_or(low); 4]
                }
                Op::Spline8Chain(k) => {
                    let [recursion, x] = [args[0], args[1]];
                    let c = constants(k, 10);
                    let low = if x[0] >= c[8][0] {
                        spline(x, &c[..4], c[8])
                    } else {
                        recursion[0]
                    };
                    [spline8_high(x, c).unwrap_or(low); 4]
                }
                Op::Gradient4(k) => gradient4(args[0], constants(k, 6)),
                Op::Gradient8(k) => gradient8(args[0], constants(k, 11)),
                Op::PushExtern { offset, .. } => [frame(offset, time); 4],
                // No vector field of the frame is known: zero, which leaves
                // the shaders on their plain paths.
                Op::PushExternVector { .. } | Op::PushHandle | Op::PopHandle => [0.0; 4],
                // The game's global channels (7, 0x7b and 0x7c in most
                // materials) scale effects up: full, as the screenshots show
                // them (Abyss, Inverted's streaks).
                Op::PushGlobalChannel => [1.0; 4],
                Op::PushFromOutput(slot) => host.read_output(slot),
                Op::PopOutput(slot) => {
                    host.output(slot, args[0]);
                    [0.0; 4]
                }
                Op::PushTemp(slot) => temps[usize::from(slot)],
                Op::PopTemp(slot) => {
                    temps[usize::from(slot)] = args[0];
                    [0.0; 4]
                }
                Op::PushObjectChannel(channel) => host.object_channel(channel),
            };
            if pushes == 1 {
                stack[base] = result;
            }
            depth = base + pushes;
        }
    }
}

fn map(a: V4, f: impl Fn(f32) -> f32) -> V4 {
    a.map(f)
}

fn zip(a: V4, b: V4, f: impl Fn(f32, f32) -> f32) -> V4 {
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2]), f(a[3], b[3])]
}

fn dot(a: V4, b: V4) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}

fn lerp(a: V4, b: V4, t: V4) -> V4 {
    [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t[i])
}

/// Clamps to `0..=1`, a NaN to 0.
#[expect(
    clippy::manual_clamp,
    reason = "clamp keeps a NaN; the game's saturate gives 0"
)]
fn saturate(a: f32) -> f32 {
    a.max(0.0).min(1.0)
}

/// The game's value of a `Frame` field: the clock for the game and render
/// times, one half for offset 4, zero for the rest.
fn frame(offset: u8, time: f32) -> f32 {
    match offset {
        0 | 1 => time,
        FRAME_HALF => 0.5,
        _ => 0.0,
    }
}

/// A parabola through each half turn of `a` (in turns), as the game's
/// estimate builds its sines from.
fn pseudo_sin(a: f32) -> f32 {
    let w = a - a.round();
    w * (8.0 - 16.0 * w.abs())
}

/// The game's sine estimate of `a` turns.
fn sin_rotations(a: f32) -> f32 {
    let y = pseudo_sin(a);
    y * (0.225 * y.abs() + 0.775)
}

/// The game's base-2 logarithm estimate: the exponent, plus a cubic of
/// the mantissa.
fn log2_estimate(a: f32) -> f32 {
    let bits = a.to_bits();
    #[expect(
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        reason = "an 8-bit exponent and a 23-bit mantissa"
    )]
    let (exponent, mantissa) = (
        ((bits >> 23) & 0xff) as i32 - 127,
        (bits & 0x7f_ffff) as f32 / 8_388_608.0,
    );
    #[expect(clippy::cast_precision_loss, reason = "an 8-bit exponent")]
    let exponent = exponent as f32;
    exponent
        + 1.423_254_5 * mantissa
        + (-0.585_421_1 + 0.162_166_66 * mantissa) * mantissa * mantissa
}

/// A smooth pseudo-random wave in `0..=1`.
fn jitter(x: f32) -> f32 {
    let rates = [4.67, 2.99, 1.08, 1.35];
    let phases = [0.52, 0.37, 0.16, 0.79];
    let mut v = 0.5;
    for (rate, phase) in rates.into_iter().zip(phases) {
        let r = x * rate + phase;
        let a = r - r.round();
        v += a * 0.25 * (8.0 - 16.0 * a.abs());
    }
    (3.0 - 2.0 * v) * v * v
}

/// A slow wandering wave around one half.
fn wander(x: f32) -> f32 {
    let rates0 = [4.08, 1.02, 3.0 / 5.37, 3.0 / 9.67];
    let phases0 = [0.92, 0.33, 0.26, 0.54];
    let rates1 = [1.83, 3.09, 0.39, 0.87];
    let phases1 = [0.12, 0.37, 0.16, 0.79];
    let weights = [0.02, 0.02, 0.28, 0.28];
    (0..4).fold(0.5, |sum, i| {
        let a = pseudo_sin(x * rates0[i] + phases0[i]);
        let b = pseudo_sin(x * rates1[i] + phases1[i]) * weights[i];
        sum + a * b
    })
}

/// A pseudo-random value in `0..1` for each whole `x`.
fn rand(x: f32) -> f32 {
    let scale = 1.0 / 1.043_501 + 1.0 / 0.794_471 + 1.0 / 0.113_777 + 1.0 / 0.015_101;
    let v = x.floor() * scale;
    let v = v - v.floor();
    let v = v * v * 251.0;
    v - v.floor()
}

/// The cubic of the segment of `thresholds` holding `x`: lane `i` holds
/// the coefficients of segment `i` across `coefficients` (cubic first),
/// starting at threshold `i`; zero below the first.
fn spline(x: V4, coefficients: &[V4], thresholds: V4) -> f32 {
    let step = |i: usize| x[i] >= thresholds[i];
    (0..4)
        .filter(|&i| step(i) && (i == 3 || !step(i + 1)))
        .map(|i| {
            let [a, b, c, d] = [0, 1, 2, 3].map(|k| coefficients[k][i]);
            (a * x[i] + b) * x[i] * x[i] + (c * x[i] + d)
        })
        .sum()
}

/// The upper four segments of an eight-segment spline, once `x` reaches
/// them.
fn spline8_high(x: V4, c: &[V4]) -> Option<f32> {
    (x[0] >= c[9][0]).then(|| spline(x, &c[4..8], c[9]))
}

/// How far `x` is through each segment from `thresholds` to `next`
/// (lanes shifted, then `last`).
fn gradient_weights(x: V4, thresholds: V4, last: f32) -> V4 {
    let next = [thresholds[1], thresholds[2], thresholds[3], last];
    [0, 1, 2, 3].map(|i| {
        let offset = x[i] - thresholds[i];
        let interval = next[i] - thresholds[i];
        if interval.abs() > 1e-4 {
            saturate(offset / interval)
        } else {
            f32::from(u8::from(offset >= 0.0))
        }
    })
}

/// A four-stop color gradient: a base color plus, per channel, deltas
/// weighted by the progress through each stop.
fn gradient4(x: V4, c: &[V4]) -> V4 {
    let offsets = zip(x, c[5], |a, b| a - b);
    let weights = if offsets == [0.0; 4] {
        [0.0; 4]
    } else {
        let next = [c[5][1], c[5][2], c[5][3], 1.0];
        [0, 1, 2, 3].map(|i| saturate(offsets[i] / (next[i] - c[5][i])))
    };
    [0, 1, 2, 3].map(|channel| c[0][channel] + dot(c[1 + channel], weights))
}

/// An eight-stop color gradient (opcode 0x49): `gradient4` with a second
/// set of deltas and thresholds.
fn gradient8(x: V4, c: &[V4]) -> V4 {
    let low = gradient_weights(x, c[9], c[10][0]);
    let high = gradient_weights(x, c[10], 1.0);
    [0, 1, 2, 3].map(|channel| c[0][channel] + dot(c[1 + channel], low) + dot(c[5 + channel], high))
}
