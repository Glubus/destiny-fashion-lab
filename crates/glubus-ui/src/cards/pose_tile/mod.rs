//! `PoseTile`: a pose or an animation of the guardian as a tile: its figure, its name under it.

use leptos::prelude::*;

/// The viewbox the figures are drawn in (width, height).
const FIGURE_BOX: &str = "0 0 64 88";

/// A button with the stick figure drawn by `path` (SVG path data in a 64×88 box) and a circle for the head at `head`. `selected` marks the current choice,
/// `playing` an animation that moves now (the figure sways).
#[component]
pub fn PoseTile(
    #[prop(into)] label: String,
    head: [f32; 2],
    path: &'static str,
    #[prop(optional, into)] selected: Signal<bool>,
    #[prop(optional, into)] playing: Signal<bool>,
    on_press: Callback<()>,
) -> impl IntoView {
    let title = label.clone();
    view! {
        <button
            type="button"
            class="gu-pose"
            class:on=move || selected.get()
            class:playing=move || selected.get() && playing.get()
            title=title
            aria-pressed=move || selected.get().to_string()
            on:click=move |_| on_press.run(())
        >
            <svg class="gu-pose-figure" viewBox=FIGURE_BOX aria-hidden="true" focusable="false">
                <path d=path></path>
                <circle cx=head[0] cy=head[1] r="5.2"></circle>
            </svg>
            <span class="gu-pose-name">{label}</span>
        </button>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "pose_tile", css: include_str!("pose_tile.css"), min: include_str!(concat!(env!("OUT_DIR"), "/pose_tile.min.css")) };
