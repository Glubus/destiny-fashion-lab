//! Leptos editor of Destiny Fashion Lab: rendered by the server
//! (`ssr` feature), hydrated in the browser (`hydrate` feature, which also
//! brings the 3D viewer).

#[cfg(feature = "ssr")]
pub mod style;

use glubus_ui::SiteFooter;
use leptos::prelude::*;
use leptos_meta::{MetaTags, Title, provide_meta_context};
use leptos_router::{
    SsrMode,
    components::{Route, Router, Routes},
    path,
};

use pages::{
    APPLY_SAVED, AccentPicker, ChangelogNotice, ChangelogPage, Creator, EditorPage, Gallery,
    ImportToast, Landing, LoadoutsPage, Look, MyOutfitsPage, NavBar, NotFound, SITE_NAME,
    SavedPage, Shared,
};
use state::{account, outfit, owned, saved};
/// Where the source code is published.
const SOURCE_URL: &str = "https://github.com/Glubus/destiny-fashion-lab";

/// The HTML document around the app; `stylesheet` is where the site's one
/// sheet is served (`style::BUNDLE`).
pub fn shell(options: LeptosOptions, stylesheet: &'static str) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <link rel="stylesheet" href=stylesheet/>
                <script inner_html=APPLY_SAVED></script>
                <HydrationScripts options/>
                <MetaTags/>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    provide_context(outfit::ActiveEditor(RwSignal::new(None)));
    account::provide();
    saved::provide();
    owned::provide();
    view! {
        <Title text=SITE_NAME/>
        <Router>
            <NavBar/>
            <main id="content" class="route">
                <Routes fallback=|| view! { <NotFound/> }>
                    <Route path=path!("") view=Landing/>
                    <Route path=path!("/editor") view=EditorPage/>
                    <Route path=path!("/o/:code") view=Shared ssr=SsrMode::Async/>
                    <Route path=path!("/look/:link") view=Look ssr=SsrMode::Async/>
                    <Route path=path!("/gallery") view=Gallery ssr=SsrMode::Async/>
                    <Route path=path!("/changelog") view=ChangelogPage/>
                    <Route path=path!("/loadouts") view=LoadoutsPage/>
                    <Route path=path!("/saved") view=SavedPage/>
                    <Route path=path!("/me/outfits") view=MyOutfitsPage/>
                    <Route path=path!("/creator/:id") view=Creator ssr=SsrMode::Async/>
                </Routes>
            </main>
            <SiteFooter>
                <AccentPicker/>
                <p><a href=SOURCE_URL rel="noopener" target="_blank">"Source code on GitHub"</a>" · GPL-3.0"</p>
                <p>"Not affiliated with Bungie. Destiny 2 and its content are trademarks and copyrights of Bungie, Inc."</p>
            </SiteFooter>
            <ImportToast/>
            <ChangelogNotice version=env!("CARGO_PKG_VERSION")/>
        </Router>
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_newest_release_is_the_app_version() {
        assert_eq!(
            pages::RELEASES.first().map(|release| release.version),
            Some(env!("CARGO_PKG_VERSION")),
            "bump the version in crates/app/Cargo.toml with each release in pages::RELEASES"
        );
    }
}
