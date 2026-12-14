//! `PatternBars`: what a chart is made of, one coloured bar per pattern, the longest as long as the box.

use leptos::prelude::*;

#[derive(Clone, Debug)]
pub struct Pattern {
    /// The pattern's colour is the page's `--pat-<id>`.
    pub id: &'static str,
    pub name: &'static str,
    pub value: f64,
}

#[component]
pub fn PatternBars(patterns: Vec<Pattern>) -> impl IntoView {
    let top = patterns.iter().map(|pattern| pattern.value).fold(0.0_f64, f64::max);
    (top > 0.0).then(|| {
        view! {
            <div class="pattern-bars" aria-label="Pattern ratings">
                {patterns.into_iter().map(|pattern| view! {
                    <div class="pattern-bar" style=format!("--p:var(--pat-{})", pattern.id)>
                        <span>{pattern.name}</span>
                        <i><u style=format!("width:{:.1}%", pattern.value / top * 100.0)></u></i>
                        <b>{format!("{:.1}", pattern.value)}</b>
                    </div>
                }).collect_view()}
            </div>
        }
    })
}

crate::css::sheet!("pattern_bars");
