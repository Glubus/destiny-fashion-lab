//! `Toggle`: an on/off choice as a chip, for a filter that narrows a list.

use crate::identity::icon::Icon;
use leptos::prelude::*;

/// A button that is on or off (`on`); the page flips its signal in `on_toggle`. Its `icon` leads the label; without one, a check shows while it is on.
#[component]
pub fn Toggle(#[prop(into)] label: String, #[prop(optional)] icon: Option<Icon>, #[prop(into)] on: Signal<bool>, on_toggle: Callback<()>) -> impl IntoView {
    let mark = move || match icon {
        Some(icon) => Some(crate::icon(icon, 14).into_any()),
        None => on.get().then(|| crate::icon(Icon::Check, 13).into_any()),
    };
    view! {
        <button type="button" class="gu-toggle" aria-pressed=move || on.get().to_string() on:click=move |_| on_toggle.run(())>
            <span class="gu-toggle-mark" aria-hidden="true">{mark}</span>
            {label}
        </button>
    }
}

crate::css::sheet!("toggle");

#[cfg(all(test, feature = "ssr"))]
mod render_tests {
    use super::*;
    use crate::test_support::html;

    #[test]
    fn an_icon_leads_the_label_and_a_plain_toggle_shows_a_check_only_when_on() {
        let with_icon = html(|| view! { <Toggle label="Effect" icon=Icon::Sparkles on=false on_toggle=Callback::new(|()| ())/> });
        assert!(with_icon.contains("<svg") && with_icon.contains(r#"aria-pressed="false""#), "{with_icon}");
        let off = html(|| view! { <Toggle label="Owned only" on=false on_toggle=Callback::new(|()| ())/> });
        assert!(!off.contains("<svg"), "{off}");
        let on = html(|| view! { <Toggle label="Owned only" on=true on_toggle=Callback::new(|()| ())/> });
        assert!(on.contains("<svg") && on.contains(r#"aria-pressed="true""#), "{on}");
    }
}
