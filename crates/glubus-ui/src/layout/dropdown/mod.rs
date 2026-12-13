//! `Dropdown`: a panel that opens under a button.

use leptos::prelude::*;

/// `trigger` is the button (it flips `open` itself), `children` the panel, shown while `open` is set. The panel hangs from the trigger's right edge, or with
/// `leftward` from its left edge, for a trigger on the left of the page.
#[component]
pub fn Dropdown(open: RwSignal<bool>, #[prop(into)] trigger: ViewFn, #[prop(optional)] leftward: bool, children: ChildrenFn) -> impl IntoView {
    view! {
        <div class="gu-drop" class:leftward=leftward>
            {trigger.run()} <div class="gu-drop-panel" hidden=move || !open.get()>
                {children()}
            </div>
        </div>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "dropdown", css: include_str!("dropdown.css"), min: include_str!(concat!(env!("OUT_DIR"), "/dropdown.min.css")) };
