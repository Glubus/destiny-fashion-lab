//! The site's accent colour: the blue of the links, the chosen rows and the
//! buttons. A visitor picks one of the subclasses' colours or any other, and
//! this browser remembers it.

use glubus_ui::{Swatch, Swatches};
use leptos::prelude::*;

/// Where the browser keeps the colour.
#[cfg(feature = "hydrate")]
const KEY: &str = "dfl-accent";
/// The stylesheet's own accent.
const DEFAULT: &str = "#6aa8ff";
/// The choices: a name and its `#rrggbb`.
const PRESETS: [(&str, &str); 6] = [
    ("Default", DEFAULT),
    ("Arc", "#7aecf3"),
    ("Solar", "#f0631e"),
    ("Void", "#b184c5"),
    ("Strand", "#35e366"),
    ("Prismatic", "#e6a5ff"),
];

/// Runs in the page's head, before the first paint: puts the saved colour
/// on the page, so it never shows the blue first.
pub const APPLY_SAVED: &str = r#"try{var c=localStorage.getItem("dfl-accent");if(/^#[0-9a-f]{6}$/i.test(c))document.documentElement.setAttribute("style","--pv-accent:"+c)}catch(e){}"#;

/// `#rrggbb` as its channels.
fn channels(color: &str) -> Option<[u8; 3]> {
    let hex = color.strip_prefix('#').filter(|hex| hex.len() == 6)?;
    let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// The relative luminance of a colour, from 0 (black) to 1 (white).
fn luminance([red, green, blue]: [u8; 3]) -> f32 {
    let linear = |channel: u8| {
        let value = f32::from(channel) / 255.0;
        if value <= 0.039_28 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue)
}

/// Darkest accent the dark text on the buttons and the links on the dark
/// page can both bear.
const MIN_LUMINANCE: f32 = 0.2;

/// `color` as an accent: itself, or lightened towards white until it reads
/// on the dark page. `None` when it is not `#rrggbb`.
fn readable(color: &str) -> Option<String> {
    let mut channels = channels(color)?;
    let mut light = 0.0_f32;
    while luminance(channels) < MIN_LUMINANCE && light < 1.0 {
        light += 0.05;
        channels = channels.map(|channel| {
            let mixed = f32::from(channel) + (255.0 - f32::from(channel)) * 0.05;
            mixed.round().clamp(0.0, 255.0) as u8
        });
    }
    let [red, green, blue] = channels;
    Some(format!("#{red:02x}{green:02x}{blue:02x}"))
}

/// Puts `color` (`None`: the stylesheet's) on the page and in the browser.
#[cfg(feature = "hydrate")]
fn apply(color: Option<&str>) {
    let storage = leptos::prelude::window().local_storage().ok().flatten();
    let root = leptos::prelude::document().document_element();
    match color {
        Some(color) => {
            let _ = root.map(|root| root.set_attribute("style", &format!("--pv-accent:{color}")));
            if let Some(storage) = storage {
                let _ = storage.set_item(KEY, color);
            }
        }
        None => {
            let _ = root.map(|root| root.remove_attribute("style"));
            if let Some(storage) = storage {
                let _ = storage.remove_item(KEY);
            }
        }
    }
}

/// The colour this browser saved.
#[cfg(feature = "hydrate")]
fn saved() -> Option<String> {
    let storage = leptos::prelude::window().local_storage().ok().flatten()?;
    storage
        .get_item(KEY)
        .ok()
        .flatten()
        .and_then(|color| readable(&color))
}

/// The row of colours, and a field for any other, for the foot of the page.
#[component]
pub fn AccentPicker() -> impl IntoView {
    // `None` is the stylesheet's colour. Known once the browser has run.
    let chosen = RwSignal::new(None::<String>);
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| chosen.set(saved()));
    let choose = Callback::new(move |color: Option<String>| {
        #[cfg(feature = "hydrate")]
        apply(color.as_deref());
        chosen.set(color);
    });
    let options = PRESETS
        .map(|(label, color)| Swatch {
            label: label.to_owned(),
            color: color.to_owned(),
        })
        .to_vec();
    let selected = Signal::derive(move || {
        let color = chosen.get();
        let current = color.as_deref().unwrap_or(DEFAULT);
        PRESETS
            .iter()
            .position(|(_, preset)| *preset == current)
            .into_iter()
            .collect()
    });
    let on_toggle = Callback::new(move |index: usize| {
        if let Some((_, color)) = PRESETS.get(index) {
            choose.run((*color != DEFAULT).then(|| (*color).to_owned()));
        }
    });
    view! {
        <div class="accent-picker">
            <Swatches label="Accent color" options selected on_toggle/>
            <label class="accent-custom">
                "Custom"
                <input
                    type="color"
                    prop:value=move || chosen.get().unwrap_or_else(|| DEFAULT.to_owned())
                    on:change=move |event| {
                        if let Some(color) = readable(&event_target_value(&event)) {
                            choose.run(Some(color));
                        }
                    }
                />
            </label>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_that_reads_stays_and_a_dark_one_is_lightened() {
        assert_eq!(readable("#6AA8FF").as_deref(), Some("#6aa8ff"));
        let lightened = readable("#000000").expect("a colour");
        assert!(channels(&lightened).is_some_and(|c| luminance(c) >= MIN_LUMINANCE));
        let navy = readable("#101060").expect("a colour");
        assert!(navy.starts_with('#') && navy != "#101060");
        assert!(channels(&navy).is_some_and(|c| luminance(c) >= MIN_LUMINANCE));
    }

    #[test]
    fn only_a_six_digit_hex_colour_is_one() {
        for junk in ["", "red", "#fff", "#12345g", "123456", "#1234567", "#ééé"] {
            assert_eq!(readable(junk), None, "{junk}");
        }
    }

    #[test]
    fn the_presets_are_colours_the_head_script_accepts() {
        for (_, color) in PRESETS {
            assert_eq!(
                readable(color).as_deref(),
                Some(color),
                "{color} is too dark"
            );
        }
    }
}
