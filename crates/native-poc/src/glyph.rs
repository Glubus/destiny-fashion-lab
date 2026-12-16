//! The Pose tab's figures: the web's generated stick figures (`dfl-types`
//! `glyphs.rs`, a head and an `M`/`L` path in a 64×88 box) drawn here into
//! the image element GPUI takes. The site draws the same path as inline SVG;
//! the native shell rasterises it once per key, so a tile is a figure, not a
//! letter, and nothing is downloaded.

use std::sync::Arc;

use gpui::RenderImage;

/// The figure's box, as `pose_tile.css`'s viewBox.
const BOX: [u32; 2] = [64, 88];
/// Stroke width, in box pixels (the web's 1.6 at 64 wide).
const STROKE: f32 = 2.5;
/// The figure's colour, the theme's `--pv-text`.
const INK: [u8; 4] = [236, 238, 243, 255];

/// A figure as an RGBA image, transparent around it.
#[must_use]
pub fn draw(key: &str) -> image::RgbaImage {
    let glyph = dfl_types::glyphs::of(key);
    let mut canvas = image::RgbaImage::from_pixel(BOX[0], BOX[1], image::Rgba([0, 0, 0, 0]));
    // The head: a filled circle, as the web's `<circle r="5.2">`.
    disc(&mut canvas, glyph.head, 5.2, INK);
    let mut points = Vec::new();
    // SVG's compact form: the command letter is glued to its first number
    // (`M32 49.9 L32 48`), so a token is read as command plus x, then y.
    let mut tokens = glyph.path.split_whitespace();
    while let Some(token) = tokens.next() {
        let Some(command) = token.chars().next() else {
            continue;
        };
        if command != 'M' && command != 'L' {
            continue;
        }
        let rest = &token[1..];
        let x = if rest.is_empty() {
            tokens.next().and_then(|v| v.parse::<f32>().ok())
        } else {
            rest.parse::<f32>().ok()
        };
        let Some(x) = x else {
            continue;
        };
        let Some(y) = tokens.next().and_then(|v| v.parse::<f32>().ok()) else {
            continue;
        };
        points.push([x, y]);
    }
    for pair in points.windows(2) {
        segment(&mut canvas, pair[0], pair[1], STROKE, INK);
    }
    canvas
}

/// The figure as the image element GPUI draws.
#[must_use]
pub fn image(key: &str) -> Arc<RenderImage> {
    Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(
        draw(key)
    )]))
}

/// Every pixel within `radius` of `centre` gets `colour`.
fn disc(canvas: &mut image::RgbaImage, centre: [f32; 2], radius: f32, colour: [u8; 4]) {
    let (cx, cy) = (centre[0], centre[1]);
    let low_x = (cx - radius).floor().max(0.0) as u32;
    let high_x = ((cx + radius).ceil() as u32).min(BOX[0] - 1);
    let low_y = (cy - radius).floor().max(0.0) as u32;
    let high_y = ((cy + radius).ceil() as u32).min(BOX[1] - 1);
    for y in low_y..=high_y {
        for x in low_x..=high_x {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            if dx * dx + dy * dy <= radius * radius {
                canvas.put_pixel(x, y, image::Rgba(colour));
            }
        }
    }
}

/// A thick line from `a` to `b`, stamped in half-pixel steps.
fn segment(canvas: &mut image::RgbaImage, a: [f32; 2], b: [f32; 2], width: f32, colour: [u8; 4]) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = (dx * dx + dy * dy).sqrt().max(0.001);
    let steps = (length * 2.0).ceil() as usize;
    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        disc(canvas, [a[0] + dx * t, a[1] + dy * t], width * 0.5, colour);
    }
}

#[cfg(test)]
mod tests {
    use super::{draw, image};

    fn inked(canvas: &image::RgbaImage) -> usize {
        canvas.pixels().filter(|pixel| pixel.0[3] > 0).count()
    }

    #[test]
    fn every_pose_and_emote_draws_a_figure() {
        let keys: Vec<&str> = dfl_types::pose::Preset::ALL
            .map(dfl_types::pose::Preset::key)
            .into_iter()
            .chain(dfl_types::motion::Animation::ALL.map(dfl_types::motion::Animation::id))
            .collect();
        for key in &keys {
            assert!(inked(&draw(key)) > 180, "{key} is a head, not a figure");
        }
        let named = ["wave", "dance", "clap", "thumbs_up", "bow", "relaxed"];
        let mut seen = std::collections::BTreeSet::new();
        for key in named {
            seen.insert(draw(key).into_raw());
        }
        assert_eq!(seen.len(), named.len(), "named figures differ");
    }

    #[test]
    fn a_tile_is_not_a_monogram() {
        let wave = draw("wave");
        let dance = draw("dance");
        assert_ne!(wave.into_raw(), dance.into_raw());
        let _ = image("clap");
    }
}
