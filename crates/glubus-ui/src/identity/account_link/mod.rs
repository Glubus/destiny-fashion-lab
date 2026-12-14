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

crate::css::sheet!("account_link");
