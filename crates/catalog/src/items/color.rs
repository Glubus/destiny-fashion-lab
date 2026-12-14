//! The dominant color family of a shader, read from its icon: what the
//! picker shows is what the filter goes by (the dyes' tints say little, the
//! textures carry the color).
//!
//! The icon is shrunk to [`SIDE`] pixels square, and every colorful pixel
//! votes for the family of its hue with its chroma. When the icon has no
//! color to speak of, its lightness tells black, gray or white.

use dfl_types::catalog::ShaderColor;
use image::{RgbImage, imageops};

/// Side of the shrunk icon the pixels are read from.
const SIDE: u32 = 32;

/// Pixels with less chroma than this, or with no channel above
/// [`MIN_VALUE`], do not vote: grays and blacks have no hue.
const MIN_CHROMA: f32 = 0.10;
const MIN_VALUE: f32 = 0.12;

/// An icon whose mean chroma is below this has no dominant hue.
const MIN_MEAN_CHROMA: f32 = 0.06;

/// Mean lightness bounds of the achromatic icons: black below the first,
/// white above the second.
const BLACK_BELOW: f32 = 0.22;
const WHITE_ABOVE: f32 = 0.62;

/// The family of hue `hue` (degrees, 0 to 360), before lightness tells
/// browns and pinks from oranges, yellows and reds.
fn hue_family(hue: f32) -> ShaderColor {
    match hue {
        h if h < 15.0 => ShaderColor::Red,
        h if h < 40.0 => ShaderColor::Orange,
        h if h < 68.0 => ShaderColor::Yellow,
        h if h < 160.0 => ShaderColor::Green,
        h if h < 200.0 => ShaderColor::Cyan,
        h if h < 255.0 => ShaderColor::Blue,
        h if h < 290.0 => ShaderColor::Purple,
        h if h < 340.0 => ShaderColor::Pink,
        _ => ShaderColor::Red,
    }
}

/// The hue, in degrees, of a color whose channels are `r`, `g`, `b` (0 to
/// 1), `max` the strongest and `chroma` its distance to the weakest.
fn hue(r: f32, g: f32, b: f32, max: f32, chroma: f32) -> f32 {
    let sector = if (max - r).abs() < f32::EPSILON {
        ((g - b) / chroma).rem_euclid(6.0)
    } else if (max - g).abs() < f32::EPSILON {
        (b - r) / chroma + 2.0
    } else {
        (r - g) / chroma + 4.0
    };
    sector * 60.0
}

/// The family of a color with a hue (enough chroma and value), channels
/// `r`, `g`, `b` in 0 to 1: its hue's, with the browns and pinks that
/// lightness tells from oranges, yellows and reds.
pub(super) fn chromatic_family(
    r: f32,
    g: f32,
    b: f32,
    max: f32,
    chroma: f32,
    light: f32,
) -> ShaderColor {
    match hue_family(hue(r, g, b, max, chroma)) {
        ShaderColor::Orange | ShaderColor::Yellow
            if max < 0.55 || (chroma < 0.3 && light < 0.5) =>
        {
            ShaderColor::Brown
        }
        ShaderColor::Red if light > 0.68 => ShaderColor::Pink,
        family => family,
    }
}

/// The dominant color of a shader's icon.
#[must_use]
pub fn dominant(icon: &RgbImage) -> ShaderColor {
    let small = imageops::resize(icon, SIDE, SIDE, imageops::FilterType::Triangle);
    let mut votes = [0.0_f32; ShaderColor::ALL.len()];
    let (mut lightness, mut chroma_sum, mut voted) = (0.0_f32, 0.0_f32, false);
    for pixel in small.pixels() {
        let [r, g, b] = pixel.0.map(|channel| f32::from(channel) / 255.0);
        let max = r.max(g).max(b);
        let chroma = max - r.min(g).min(b);
        let light = (max + (max - chroma)) / 2.0;
        lightness += light;
        chroma_sum += chroma;
        if chroma < MIN_CHROMA || max < MIN_VALUE {
            continue;
        }
        let family = chromatic_family(r, g, b, max, chroma, light);
        votes[family as usize] += chroma;
        voted = true;
    }
    let pixels = (small.width() * small.height()) as f32;
    if !voted || chroma_sum / pixels < MIN_MEAN_CHROMA {
        let mean = lightness / pixels;
        return if mean < BLACK_BELOW {
            ShaderColor::Black
        } else if mean > WHITE_ABOVE {
            ShaderColor::White
        } else {
            ShaderColor::Gray
        };
    }
    let mut best = 0;
    for (index, vote) in votes.iter().enumerate() {
        if *vote > votes[best] {
            best = index;
        }
    }
    ShaderColor::ALL[best]
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use super::*;

    fn flat(color: [u8; 3]) -> RgbImage {
        RgbImage::from_pixel(64, 64, Rgb(color))
    }

    /// `base` with a `color` square covering a quarter of it.
    fn with_patch(base: [u8; 3], color: [u8; 3]) -> RgbImage {
        let mut image = flat(base);
        for y in 0..32 {
            for x in 0..32 {
                image.put_pixel(x, y, Rgb(color));
            }
        }
        image
    }

    #[test]
    fn a_saturated_area_wins_over_the_gray_around_it() {
        assert_eq!(
            dominant(&with_patch([128; 3], [30, 80, 220])),
            ShaderColor::Blue
        );
    }

    #[test]
    fn each_hue_is_in_its_family() {
        for (color, expected) in [
            ([220, 30, 30], ShaderColor::Red),
            ([240, 130, 30], ShaderColor::Orange),
            ([240, 210, 30], ShaderColor::Yellow),
            ([40, 180, 60], ShaderColor::Green),
            ([30, 190, 210], ShaderColor::Cyan),
            ([40, 80, 220], ShaderColor::Blue),
            ([140, 60, 210], ShaderColor::Purple),
            ([230, 70, 160], ShaderColor::Pink),
        ] {
            assert_eq!(dominant(&flat(color)), expected, "{color:?}");
        }
    }

    #[test]
    fn an_icon_without_color_is_black_gray_or_white() {
        assert_eq!(dominant(&flat([40; 3])), ShaderColor::Black);
        assert_eq!(dominant(&flat([128; 3])), ShaderColor::Gray);
        assert_eq!(dominant(&flat([235, 235, 240])), ShaderColor::White);
    }

    #[test]
    fn dark_and_muted_warm_colors_are_brown() {
        assert_eq!(dominant(&flat([120, 80, 40])), ShaderColor::Brown);
        assert_eq!(dominant(&flat([150, 120, 80])), ShaderColor::Brown);
    }

    #[test]
    fn a_light_red_is_pink() {
        assert_eq!(dominant(&flat([255, 160, 160])), ShaderColor::Pink);
    }

    #[test]
    fn the_icon_is_read_at_any_size() {
        let tiny = RgbImage::from_pixel(1, 1, Rgb([40, 80, 220]));
        assert_eq!(dominant(&tiny), ShaderColor::Blue);
        let big = RgbImage::from_pixel(300, 200, Rgb([220, 30, 30]));
        assert_eq!(dominant(&big), ShaderColor::Red);
    }
}
