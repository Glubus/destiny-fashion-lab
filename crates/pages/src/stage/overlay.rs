//! What the stage's overlays leave free: the view shift frames the guardian
//! in that part of the canvas.

/// The least free band, as a fraction of the canvas, worth framing into.
pub(super) const MIN_FREE: f32 = 0.1;

/// The part of the canvas an overlay leaves free, as fractions of the
/// canvas (x, y, width, height from its top-left corner).
///
/// `overlay` is the box covering the canvas, as left, top, right and
/// bottom fractions; `inset` is how much of the canvas top stays clear for
/// the bar above the stage. The wider of the bands beside the overlay or
/// above or below it is chosen; a band that reaches the canvas top starts
/// below `inset`. `None` when no band is wide or tall enough, or the inset
/// leaves one nothing.
pub(super) fn free_rect(overlay: [f32; 4], inset: f32) -> Option<[f32; 4]> {
    let inset = inset.clamp(0.0, 1.0);
    let [left, top, right, bottom] = overlay;
    let (free_left, free_right) = (left, 1.0 - right);
    let (free_top, free_bottom) = ((top - inset).max(0.0), 1.0 - bottom);
    let horizontal = free_left.max(free_right);
    let vertical = free_top.max(free_bottom);
    if horizontal >= vertical && horizontal >= MIN_FREE {
        let height = 1.0 - inset;
        if height < MIN_FREE {
            return None;
        }
        if free_left >= free_right {
            Some([0.0, inset, left, height])
        } else {
            Some([right, inset, 1.0 - right, height])
        }
    } else if vertical >= MIN_FREE {
        if free_top >= free_bottom {
            Some([0.0, inset, 1.0, free_top])
        } else {
            Some([0.0, bottom, 1.0, free_bottom])
        }
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::free_rect;

    /// A flyout over the left of a desktop stage, with the bar above it.
    const LEFT: [f32; 4] = [0.017, 0.066, 0.741, 0.986];

    #[test]
    fn a_side_band_starts_below_the_bar() {
        assert_eq!(
            free_rect(LEFT, 0.0),
            Some([0.741, 0.0, 0.259, 1.0]),
            "without a bar the band reaches the canvas top"
        );
        assert_eq!(
            free_rect(LEFT, 0.075),
            Some([0.741, 0.075, 0.259, 0.925]),
            "the band starts below the bar and keeps its width"
        );
    }

    #[test]
    fn a_top_band_starts_below_the_bar() {
        // The phone's sheet: full width, the stage's top left free.
        let sheet = [0.0, 0.565, 1.0, 1.0];
        assert_eq!(
            free_rect(sheet, 0.13),
            Some([0.0, 0.13, 1.0, 0.435]),
            "the band between the bar and the sheet"
        );
    }

    #[test]
    fn a_bottom_band_keeps_the_inset_out_of_it() {
        // A flyout over the top leaves the canvas below it.
        let top = [0.0, 0.0, 1.0, 0.5];
        assert_eq!(free_rect(top, 0.1), Some([0.0, 0.5, 1.0, 0.5]));
    }

    #[test]
    fn an_inset_past_the_band_leaves_nothing() {
        let sheet = [0.0, 0.565, 1.0, 1.0];
        assert_eq!(free_rect(sheet, 0.6), None, "no room above the sheet");
        assert_eq!(free_rect(LEFT, 1.0), None, "no room beside the flyout");
        assert_eq!(free_rect(LEFT, 0.95), None, "a sliver is not worth it");
    }
}
