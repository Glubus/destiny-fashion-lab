//! The game's TFX bytecode: the small stack programs it runs every frame to
//! feed shader constants. A dye's program rewrites the dye's material
//! properties ([`crate::DyeProgram`]); a gear material's program fills the
//! constant buffer of its pixel shader ([`crate::Effect`]).
//!
//! [`Program::new`] checks a program once, so running it cannot fail. The
//! values the game supplies come from a [`Host`].

mod math;
mod op;

use math::{
    dot, frame, gradient4, gradient8, jitter, lerp, log2_estimate, map, rand, saturate,
    sin_rotations, spline, spline8_high, wander, zip,
};
use op::Op;

/// A `float4` of the VM.
pub(crate) type V4 = [f32; 4];

const STACK: usize = 32;
const TEMPS: usize = 16;
/// The `Frame` extern: offsets 0 and 1 are the game and render time.
const EXTERN_FRAME: u8 = 1;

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
