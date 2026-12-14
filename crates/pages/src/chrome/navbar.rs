//! The navigation bar of every page: the brand, the pages, and the account.

use glubus_ui::{NavItem, SiteHeader};
use leptos::prelude::*;
use leptos_router::hooks::use_location;

use super::account::AccountTools;

use dfl_types::account::Me;
use state::account::Session;

use crate::SITE_NAME;

/// The link a path belongs to: a shared outfit opens in the editor.
fn section(path: &str) -> String {
    if path.starts_with("/o/") {
        "/editor"
    } else {
        path
    }
    .to_owned()
}

#[component]
pub fn NavBar() -> impl IntoView {
    let Session(me) = expect_context();
    let location = use_location();
    let current = Signal::derive(move || section(&location.pathname.get()));
    // `/api` is the server's Scalar page, outside the router, and for a desk:
    // the phone's menu leaves it out. The loadouts and the saved outfits are
    // the signed-in user's own.
    let links = move || {
        let signed_in = matches!(
            me.get(),
            Some(Me {
                signed_in: true,
                ..
            })
        );
        let page = |path: &str, label: &str| NavItem {
            path: path.to_owned(),
            href: path.to_owned(),
            label: label.to_owned(),
            external: false,
            wide_only: false,
        };
        let mut links = vec![page("/editor", "Editor"), page("/gallery", "Gallery")];
        if signed_in {
            links.push(page("/loadouts", "Loadouts"));
            links.push(page("/saved", "Saved"));
        }
        links.push(page("/changelog", "Changelog"));
        links.push(NavItem {
            external: true,
            wide_only: true,
            ..page("/api", "API")
        });
        links
    };
    // Rebuilt when the session is known, which adds or drops the link.
    view! {
        {move || {
            view! { <SiteHeader links=links() brand=SITE_NAME current tools=|| view! { <AccountTools/> }/> }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::section;

    #[test]
    fn a_shared_outfit_is_the_editor() {
        assert_eq!(section("/o/AbCd1234"), "/editor");
        assert_eq!(section("/gallery"), "/gallery");
    }
}
