//! `TilePanel`, `TileSection`, `TileBar`: a panel of tile groups under small headings (the editor's Pose tab). In a `CollapsibleColumn` that is collapsed the headings and the foot go
//! and each group keeps its tiles, one under the other.

use leptos::prelude::*;

/// Which heading a section has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TileLevel {
    /// A capitalised label, for the panel's main parts.
    #[default]
    Title,
    /// A plain line under a title, for the parts of one.
    Subtitle,
}

/// The panel: its parts one under the other. `foot` goes under them, apart.
#[component]
pub fn TilePanel(#[prop(optional)] foot: Option<ViewFn>, children: Children) -> impl IntoView {
    view! {
        <div class="gu-tile-panel">
            {children()} {foot.map(|foot| view! { <div class="gu-tile-foot gu-col-hide">{foot.run()}</div> })}
        </div>
    }
}

/// A heading and its group of tiles: the group is named by the heading to assistive technology.
#[component]
pub fn TileSection(#[prop(into)] title: String, #[prop(optional)] level: TileLevel, children: Children) -> impl IntoView {
    let label = title.clone();
    let heading = match level {
        TileLevel::Title => view! { <h3 class="gu-tile-title gu-col-hide">{title}</h3> }.into_any(),
        TileLevel::Subtitle => view! { <h4 class="gu-tile-subtitle gu-col-hide">{title}</h4> }.into_any(),
    };
    view! {
        {heading}
        <div class="gu-tiles" role="group" aria-label=label>
            {children()}
        </div>
    }
}

/// A title with a control at the other end of the line (play and pause, say), where the tiles of its parts follow in sections of their own.
#[component]
pub fn TileBar(#[prop(into)] title: String, children: Children) -> impl IntoView {
    view! {
        <div class="gu-tile-bar gu-col-hide">
            <h3 class="gu-tile-title">{title}</h3>
            {children()}
        </div>
    }
}

crate::css::sheet!("tile_section");
