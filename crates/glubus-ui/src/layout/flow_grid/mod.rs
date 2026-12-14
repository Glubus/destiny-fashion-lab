//! `FlowGrid`: cards that fill the width, as many columns as fit when each is at least `min` pixels wide (`CardGrid` has a fixed count instead).

use leptos::prelude::*;

/// The space between the cells.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FlowGap {
    /// 14 px, for small cells.
    Tight,
    /// 20 px.
    #[default]
    Roomy,
}

/// Where a cell sits when its row is taller than it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FlowAlign {
    /// It fills the row's height.
    #[default]
    Stretch,
    /// It keeps its own height, at the top.
    Start,
}

#[component]
pub fn FlowGrid(min: u16, #[prop(optional)] gap: FlowGap, #[prop(optional)] align: FlowAlign, children: Children) -> impl IntoView {
    let class = match (gap, align) {
        (FlowGap::Roomy, FlowAlign::Stretch) => "gu-flow",
        (FlowGap::Tight, FlowAlign::Stretch) => "gu-flow gu-flow-tight",
        (FlowGap::Roomy, FlowAlign::Start) => "gu-flow gu-flow-start",
        (FlowGap::Tight, FlowAlign::Start) => "gu-flow gu-flow-tight gu-flow-start",
    };
    view! {
        <div class=class style=format!("--gu-flow-min:{min}px")>
            {children()}
        </div>
    }
}

crate::css::sheet!("flow_grid");
