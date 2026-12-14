//! `Dropdown`: a panel that opens under a button.

use leptos::prelude::*;

/// `trigger` is the button (it flips `open` itself), `children` the panel, shown while `open` is set. The panel hangs from the trigger's right edge, or with
/// `leftward` from its left edge, for a trigger on the left of the page.
#[component]
pub fn Dropdown(
    open: RwSignal<bool>,
    #[prop(into)] trigger: ViewFn,
    #[prop(optional)] leftward: bool,
    /// On a phone (`(max-width: 760px)`) the button is not shown (a menu opens the panel instead) and the panel hangs from the right edge of the bar the dropdown is in.
    #[prop(optional)]
    entry: bool,
    children: ChildrenFn,
) -> impl IntoView {
    view! {
        <div class="gu-drop" class:leftward=leftward class:entry=entry>
            <div class="gu-drop-trigger">{trigger.run()}</div> <div class="gu-drop-panel" hidden=move || !open.get()>
                {children()}
            </div>
        </div>
    }
}

crate::css::sheet!("dropdown");
