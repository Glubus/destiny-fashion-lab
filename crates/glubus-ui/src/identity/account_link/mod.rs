//! `AccountLink`: the person's icon and "Log in", a link to the account.

use crate::{Icon, icon};
use leptos::prelude::*;

#[component]
pub fn AccountLink(#[prop(into)] href: String) -> impl IntoView {
    view! {
        <a class="account" href=href aria-label="Log in">
            {icon(Icon::Account, 18)}
            <span class="account-label">"Log in"</span>
        </a>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "account_link", css: include_str!("account_link.css"), min: include_str!(concat!(env!("OUT_DIR"), "/account_link.min.css")) };
