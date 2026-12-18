//! The lane math of the VM: the game's estimates, splines and gradients.

use super::V4;

/// Frame field at offset 4, defaulting to one half.
const FRAME_HALF: u8 = 4;

pub(super) fn map(a: V4, f: impl Fn(f32) -> f32) -> V4 {
    a.map(f)
}

pub(super) fn zip(a: V4, b: V4, f: impl Fn(f32, f32) -> f32) -> V4 {
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2]), f(a[3], b[3])]
}

pub(super) fn dot(a: V4, b: V4) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}

pub(super) fn lerp(a: V4, b: V4, t: V4) -> V4 {
    [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t[i])
}

/// Clamps to `0..=1`, a NaN to 0.
#[expect(
    clippy::manual_clamp,
    reason = "clamp keeps a NaN; the game's saturate gives 0"
)]
pub(super) fn saturate(a: f32) -> f32 {
    a.max(0.0).min(1.0)
}

/// The game's value of a `Frame` field: the clock for the game and render
/// times, one half for offset 4, zero for the rest.
pub(super) fn frame(offset: u8, time: f32) -> f32 {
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
pub(super) fn sin_rotations(a: f32) -> f32 {
    let y = pseudo_sin(a);
    y * (0.225 * y.abs() + 0.775)
}

/// The game's base-2 logarithm estimate: the exponent, plus a cubic of
/// the mantissa.
pub(super) fn log2_estimate(a: f32) -> f32 {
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
pub(super) fn jitter(x: f32) -> f32 {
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
pub(super) fn wander(x: f32) -> f32 {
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
pub(super) fn rand(x: f32) -> f32 {
    let scale = 1.0 / 1.043_501 + 1.0 / 0.794_471 + 1.0 / 0.113_777 + 1.0 / 0.015_101;
    let v = x.floor() * scale;
    let v = v - v.floor();
    let v = v * v * 251.0;
    v - v.floor()
}

/// The cubic of the segment of `thresholds` holding `x`: lane `i` holds
/// the coefficients of segment `i` across `coefficients` (cubic first),
/// starting at threshold `i`; zero below the first.
pub(super) fn spline(x: V4, coefficients: &[V4], thresholds: V4) -> f32 {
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
pub(super) fn spline8_high(x: V4, c: &[V4]) -> Option<f32> {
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
pub(super) fn gradient4(x: V4, c: &[V4]) -> V4 {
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
pub(super) fn gradient8(x: V4, c: &[V4]) -> V4 {
    let low = gradient_weights(x, c[9], c[10][0]);
    let high = gradient_weights(x, c[10], 1.0);
    [0, 1, 2, 3].map(|channel| c[0][channel] + dot(c[1 + channel], low) + dot(c[5 + channel], high))
}
