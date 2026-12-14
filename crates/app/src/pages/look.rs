//! How a class looks wherever the site names one: a hue and a glyph.

use leptos::prelude::*;

use crate::core::outfit::Class;

/// The class's hue, in degrees, for its banners, badges and chips.
#[must_use]
pub fn hue(class: Class) -> u16 {
    match class {
        Class::Titan => 355,
        Class::Hunter => 208,
        Class::Warlock => 38,
    }
}

/// Like [`hue`], from the class name the API gives; a neutral blue for an unknown one.
#[must_use]
pub fn hue_of(class: &str) -> u16 {
    Class::ALL
        .into_iter()
        .find(|known| known.as_str() == class)
        .map_or(208, hue)
}

/// The class's glyph, for the square of an emblem banner.
#[component]
pub fn ClassGlyph(class: Class) -> impl IntoView {
    let paths = match class {
        Class::Titan => {
            r#"<path d="M12 3 20 6v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z"/><path d="M12 8v8M8 11h8"/>"#
        }
        Class::Hunter => r#"<path d="M12 3 21 20l-9-5-9 5z"/>"#,
        Class::Warlock => r#"<path d="M4 13.5 12 6l8 7.5M4 19.5 12 12l8 7.5"/>"#,
    };
    view! { <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false" inner_html=paths></svg> }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_the_api_get_their_hue() {
        assert_eq!(hue_of("warlock"), hue(Class::Warlock));
        assert_eq!(hue_of("somebody else"), 208);
    }
}
