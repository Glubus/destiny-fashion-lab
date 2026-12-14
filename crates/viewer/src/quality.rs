//! How much a scene spends on each frame, decided once when it is made.

/// Rendering effort: the antialiasing of the canvas, the samples of the
/// ambient occlusion and how many device pixels a canvas may use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Quality {
    /// A multisampled canvas, 16-sample occlusion, up to 2 device pixels
    /// per CSS pixel: past that a lit model gains nothing a viewer can see
    /// and a 3× display pays 2.25× the pixels.
    #[default]
    Full,
    /// For phones: no multisampling (at their pixel density the jagged
    /// edges are sub-pixel), 6-sample occlusion (the box blur hides the
    /// sparser pattern) and up to 1.5 device pixels per CSS pixel, a
    /// quarter of what a 3× screen would draw.
    Light,
}

impl Quality {
    /// Samples of the ambient occlusion around each pixel.
    pub(crate) fn occlusion_samples(self) -> i32 {
        match self {
            Self::Full => 16,
            Self::Light => 6,
        }
    }

    /// The pixel ratio a canvas draws at on a display of `device` pixels per
    /// CSS pixel.
    #[must_use]
    pub fn pixel_ratio(self, device: f64) -> f64 {
        let cap = match self {
            Self::Full => 2.0,
            Self::Light => 1.5,
        };
        device.min(cap)
    }
}

#[cfg(test)]
mod tests {
    use super::Quality;

    #[test]
    fn a_dense_screen_is_drawn_at_the_cap() {
        assert_eq!(Quality::Full.pixel_ratio(3.0), 2.0);
        assert_eq!(Quality::Light.pixel_ratio(3.0), 1.5);
    }

    #[test]
    fn a_plain_screen_is_drawn_at_its_own_ratio() {
        assert_eq!(Quality::Full.pixel_ratio(1.0), 1.0);
        assert_eq!(Quality::Light.pixel_ratio(1.25), 1.25);
    }
}
