//! The site's one stylesheet: the Slate theme and base (`glubus_ui::css::BASE`),
//! GlubusUI's components, then the app's own sheets (`style/*.css`, one per
//! area), in that order. Served under a name made from its content, so a
//! browser may keep it for good.

use std::sync::LazyLock;

/// The app's sheets, after the components': a later rule wins a tie.
const OWN: [&str; 4] = [
    include_str!("../style/shell.css"),
    include_str!("../style/pages.css"),
    include_str!("../style/editor.css"),
    include_str!("../style/pose.css"),
];

pub struct Bundle {
    /// Where the browser asks for it.
    pub href: String,
    pub css: String,
}

/// FNV-1a: the same text gives the same name in every run.
fn name_of(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The sheet, built on first use.
pub static BUNDLE: LazyLock<Bundle> = LazyLock::new(|| {
    let mut css = String::from(glubus_ui::css::BASE);
    css.push('\n');
    css.push_str(&glubus_ui::css::stylesheet());
    for sheet in OWN {
        css.push('\n');
        css.push_str(sheet);
    }
    Bundle {
        href: format!("/css/site.{:016x}.css", name_of(&css)),
        css,
    }
});
