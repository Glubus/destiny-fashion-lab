//! `UpdateNotice`: what changed since a person's last visit, in a small card at the corner of the page. It does not take the focus nor block the page; its close button and Escape dismiss it.

use crate::dom::while_mounted;
use crate::{Icon, icon};
use leptos::ev;
use leptos::prelude::*;

/// A release: its version and what it changed, one short line each, in a person's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdateRelease {
    pub version: &'static str,
    pub changes: &'static [&'static str],
}

/// `version` is the app's, named in the header; `releases` (newest first) are the ones to tell about. With several, each is headed by its version.
#[component]
pub fn UpdateNotice(version: &'static str, releases: Vec<UpdateRelease>, on_close: Callback<()>) -> impl IntoView {
    while_mounted(window_event_listener(ev::keydown, move |event| {
        if event.key() == "Escape" {
            on_close.run(());
        }
    }));
    let headed = releases.len() > 1;
    view! {
        <aside class="gu-update" role="dialog" aria-labelledby="gu-update-title">
            <div class="gu-update-h">
                <h2 id="gu-update-title">"What's new"</h2>
                <span class="gu-update-version">"v"{version}</span>
                <button type="button" class="gu-update-close" aria-label="Dismiss" on:click=move |_| on_close.run(())>
                    {icon(Icon::X, 14)}
                </button>
            </div>
            <div class="gu-update-body">
                {releases
                    .into_iter()
                    .map(|release| {
                        view! {
                            <section>
                                {headed.then(|| view! { <h3>"v"{release.version}</h3> })}
                                <ul>{release.changes.iter().map(|change| view! { <li>{*change}</li> }).collect_view()}</ul>
                            </section>
                        }
                    })
                    .collect_view()}
            </div>
        </aside>
    }
}

crate::css::sheet!("update_notice");

#[cfg(all(test, feature = "ssr"))]
mod render_tests {
    use super::*;
    use crate::test_support::html;

    const NEW: UpdateRelease = UpdateRelease { version: "1.1.0", changes: &["Dark mode"] };
    const OLD: UpdateRelease = UpdateRelease { version: "1.0.1", changes: &["Faster search", "Bigger icons"] };

    #[test]
    fn one_release_lists_its_changes_without_a_version_heading() {
        let page = html(|| view! { <UpdateNotice version="1.1.0" releases=vec![NEW] on_close=Callback::new(|()| ())/> });
        assert!(page.contains(r#"role="dialog""#), "{page}");
        assert!(page.contains(r#"class="gu-update-version">v"#), "{page}");
        assert!(page.contains("1.1.0</span>"), "{page}");
        assert!(page.contains("<li>Dark mode</li>"), "{page}");
        assert!(!page.contains("<h3"), "{page}");
    }

    #[test]
    fn several_releases_are_each_headed_by_their_version() {
        let page = html(|| view! { <UpdateNotice version="1.1.0" releases=vec![NEW, OLD] on_close=Callback::new(|()| ())/> });
        assert_eq!(page.matches("<h3").count(), 2, "{page}");
        assert!(page.contains("<li>Bigger icons</li>"), "{page}");
    }
}
