//! `FacetPanel`: the filters beside a list, a form that sends its fields to the page's address.

use leptos::prelude::*;

/// `hidden` keeps what the panel's own fields do not hold (the choices made with the chips, the search, the order). `apply` is the button's name and `clear` the
/// link that drops every filter.
#[component]
pub fn FacetPanel(
    #[prop(into)] action: String,
    #[prop(into)] title: String,
    hidden: Vec<(String, String)>,
    #[prop(into)] apply: String,
    #[prop(into)] clear: String,
    #[prop(into)] clear_href: String,
    /// Whether any filter is on (the clear link only shows then).
    any: bool,
    children: Children,
) -> impl IntoView {
    view! {
        <aside class="gu-facets" aria-label=title.clone()>
            <form method="get" action=action>
                {hidden.into_iter().map(|(name, value)| view! { <input type="hidden" name=name value=value/> }).collect_view()}
                <div class="gu-facets-head">
                    <h2>{title.clone()}</h2>
                    {any.then(|| view! { <a href=clear_href>{clear}</a> })}
                </div>
                {children()}
                <button type="submit" class="gu-facets-apply">{apply}</button>
            </form>
        </aside>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "facet_panel", css: include_str!("facet_panel.css"), min: include_str!(concat!(env!("OUT_DIR"), "/facet_panel.min.css")) };
