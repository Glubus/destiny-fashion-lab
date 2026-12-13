//! Vertex colors from the data-driven vertex buffer (port of
//! `addDataDrivenBufferData`).

use crate::{Error, io::bytes::truncated};

/// Fills `colors` from `bytes`, `entries` at most, as 4 ubytes per vertex
/// whatever the buffer's declared stride.
///
/// # Errors
/// [`Error::Truncated`] when `bytes` holds fewer colors than needed.
pub(super) fn read_colors(
    bytes: &[u8],
    entries: usize,
    colors: &mut [[f32; 4]],
) -> Result<(), Error> {
    let wanted = entries.min(colors.len());
    let rgba = bytes.as_chunks::<4>().0;
    let Some(rgba) = rgba.get(..wanted) else {
        return Err(truncated("vertex color", rgba.len() * 4, bytes));
    };
    for (color, rgba) in colors.iter_mut().zip(rgba) {
        *color = rgba.map(|c| (f64::from(c) / f64::from(u8::MAX)) as f32);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rgba_bytes_up_to_the_entry_count() {
        let mut colors = [[0.5; 4]; 3];
        read_colors(&[255, 0, 0, 255, 0, 255, 0, 0], 1, &mut colors).expect("in bounds");
        assert_eq!(colors[0], [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(colors[1], [0.5; 4]);
    }

    #[test]
    fn reports_the_first_missing_color() {
        let mut colors = [[0.0; 4]; 3];
        let err = read_colors(&[0; 6], 3, &mut colors).expect_err("short buffer");
        assert!(matches!(
            err,
            Error::Truncated {
                offset: 4,
                len: 6,
                ..
            }
        ));
    }
}
