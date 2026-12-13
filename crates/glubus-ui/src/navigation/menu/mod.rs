//! `PickMenu`: a button that opens a list of links; the choice is in the address.

use leptos::prelude::*;

/// One choice of a menu: a link, with a small picture and a note when it has them.
#[derive(Clone)]
pub struct MenuItem {
    pub href: String,
    pub label: String,
    /// The address of a small picture (a flag).
    pub icon: Option<String>,
    pub note: Option<String>,
    pub on: bool,
}

/// `end` opens the list towards the left, from the button's right edge (a button at the right of the page).
#[component]
pub fn PickMenu(label: String, icon: Option<String>, items: Vec<MenuItem>, #[prop(optional)] end: bool) -> impl IntoView {
    view! {
        <details class="pick-menu" class:menu-end=end>
            <summary>
                {icon.map(|src| view! { <img class="pick-icon" src=src alt="" width="20" height="15" decoding="async"/> })}
                <span>{label}</span>
                <i class="menu-chevron" aria-hidden="true"></i>
            </summary>
            <div class="menu-panel">
                {items.into_iter().map(|item| view! {
                    <a href=item.href aria-current=item.on.then_some("true")>
                        {item.icon.map(|src| view! { <img class="pick-icon" src=src alt="" width="20" height="15" decoding="async"/> })}
                        <span>{item.label}</span>
                        {item.note.map(|note| view! { <small>{note}</small> })}
                    </a>
                }).collect_view()}
            </div>
        </details>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "menu", css: include_str!("menu.css"), min: include_str!(concat!(env!("OUT_DIR"), "/menu.min.css")) };
