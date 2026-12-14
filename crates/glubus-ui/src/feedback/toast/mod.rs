//! `Toast`: a short message over the foot of the page, for a few seconds. The page decides when it goes (a click calls `on_dismiss`).

use leptos::prelude::*;

/// What a toast tells, which sets how a screen reader hears it and how it looks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ToastKind {
    /// News: a thing was done, or is being done.
    #[default]
    Status,
    /// Something went wrong.
    Alert,
}

/// `children` are the message; `note` (when not empty) and `items` follow it: a lead-in line and a list under it (what was left out, say).
#[component]
pub fn Toast(
    #[prop(optional)] kind: ToastKind,
    #[prop(optional, into)] on_dismiss: Option<Callback<()>>,
    #[prop(optional, into)] note: String,
    #[prop(optional)] items: Vec<String>,
    children: Children,
) -> impl IntoView {
    let (class, role) = match kind {
        ToastKind::Status => ("gu-toast", "status"),
        ToastKind::Alert => ("gu-toast gu-toast-alert", "alert"),
    };
    view! {
        <div class=class role=role on:click=move |_| { if let Some(dismiss) = on_dismiss { dismiss.run(()) } }>
            {children()}
            {(!note.is_empty()).then(|| view! { <p class="gu-toast-note">{note}</p> })}
            {(!items.is_empty())
                .then(|| view! { <ul class="gu-toast-items">{items.into_iter().map(|item| view! { <li>{item}</li> }).collect_view()}</ul> })}
        </div>
    }
}

crate::css::sheet!("toast");
