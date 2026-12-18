//! How a class looks wherever the site names one: a hue and a glyph.

use leptos::prelude::*;

use dfl_types::outfit::Class;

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

/// The class's in-game glyph, filled with the text color: from
/// [destiny-icons](https://github.com/justrealmilk/destiny-icons) (CC0).
#[component]
pub fn ClassGlyph(class: Class) -> impl IntoView {
    let path = match class {
        Class::Titan => {
            "m14.839 15.979-13.178-7.609v15.218zm2.322 0 13.178 7.609v-15.218zm5.485-12.175-6.589-3.804-13.178 7.609 13.178 7.609 13.179-7.609zm0 16.784-6.589-3.805-13.178 7.609 13.178 7.608 13.179-7.608-6.59-3.805z"
        }
        Class::Hunter => {
            "m9.055 10.446 6.945-.023-6.948 10.451 6.948-.024-7.412 11.15h-7.045l7.036-10.428h-7.036l7.032-10.422h-7.032l7.507-11.126 6.95-.024zm13.89 0-6.945-10.446 6.95.024 7.507 11.126h-7.032l7.032 10.422h-7.036l7.036 10.428h-7.045l-7.412-11.15 6.948.024-6.948-10.451z"
        }
        Class::Warlock => {
            "m5.442 23.986 7.255-11.65-2.71-4.322-9.987 15.972zm5.986 0 4.28-6.849-2.717-4.333-6.992 11.182zm7.83-11.611 7.316 11.611h5.426l-10.015-15.972zm-7.26 11.611h8.004l-4.008-6.392zm6.991-11.182-2.703 4.324 4.302 6.858h5.413zm-5.707-.459 2.71-4.331 2.71 4.331-2.703 4.326z"
        }
    };
    view! {
        <svg viewBox="0 0 32 32" aria-hidden="true" focusable="false">
            <path d=path></path>
        </svg>
    }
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
