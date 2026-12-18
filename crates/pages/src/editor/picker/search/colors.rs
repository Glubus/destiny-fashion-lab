//! The color filter's choice.

use dfl_types::catalog::ShaderColor;
use dfl_types::query::catalog::CatalogQuery;

/// Chooses `color` or lets it go: past [`CatalogQuery::MAX_COLORS`] chosen,
/// the first chosen one goes.
pub(in crate::editor) fn toggle_color(colors: &mut Vec<ShaderColor>, color: ShaderColor) {
    if let Some(at) = colors.iter().position(|chosen| *chosen == color) {
        colors.remove(at);
        return;
    }
    colors.push(color);
    if colors.len() > CatalogQuery::MAX_COLORS {
        colors.remove(0);
    }
}

#[cfg(test)]
mod tests {
    use super::{ShaderColor, toggle_color};

    #[test]
    fn a_third_color_lets_the_first_go() {
        let mut colors = Vec::new();
        for color in [ShaderColor::Red, ShaderColor::Black, ShaderColor::Blue] {
            toggle_color(&mut colors, color);
        }
        assert_eq!(colors, [ShaderColor::Black, ShaderColor::Blue]);
    }

    #[test]
    fn a_chosen_color_pressed_again_goes() {
        let mut colors = vec![ShaderColor::Red, ShaderColor::Black];
        toggle_color(&mut colors, ShaderColor::Red);
        assert_eq!(colors, [ShaderColor::Black]);
    }
}
