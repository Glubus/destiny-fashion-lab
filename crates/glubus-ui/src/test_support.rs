//! Helpers of the render tests (`ssr` feature).

use hydration_context::SsrSharedContext;
use leptos::prelude::*;
use leptos::tachys::view::RenderHtml;
use std::sync::Arc;

/// The HTML the server would write for the view `build` makes, inside the reactive owner of a server render (no window, so browser-only effects stay off).
pub(crate) fn html<V: RenderHtml>(build: impl FnOnce() -> V) -> String {
    Owner::new_root(Some(Arc::new(SsrSharedContext::new()))).with(|| build().to_html())
}
