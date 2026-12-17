//! `Dropdown`: a panel that opens under a button.

use leptos::prelude::*;

/// `trigger` is the button (it flips `open` itself), `children` the panel, shown while `open` is set. The panel hangs from the trigger's right edge, or with
/// `leftward` from its left edge, for a trigger on the left of the page.
#[component]
pub fn Dropdown(
    open: RwSignal<bool>,
    #[prop(into)] trigger: ViewFn,
    #[prop(optional)] leftward: bool,
    /// A panel of 380 px instead of 280, for rows of icons.
    #[prop(optional)]
    wide: bool,
    /// A panel that may be taller than the window: it scrolls.
    #[prop(optional)]
    scroll: bool,
    children: ChildrenFn,
) -> impl IntoView {
    view! {
        <div class="gu-drop" class:leftward=leftward class:wide=wide class:scroll=scroll>
            <div class="gu-drop-trigger">{trigger.run()}</div> <div class="gu-drop-panel" hidden=move || !open.get()>
                {children()}
            </div>
        </div>
    }
}

crate::css::sheet!("dropdown");
