//! `UpdateNotice`: what changed since a person's last visit, in a small card at the corner of the page. It does not take the focus nor block the page; its close button and Escape dismiss it.

use crate::dom::while_mounted;
use crate::{Icon, icon};
use leptos::ev;
use leptos::prelude::*;

/// What a change is, shown as a label before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    New,
    Improved,
    Fixed,
}

impl ChangeKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::New => "New",
            Self::Improved => "Improved",
            Self::Fixed => "Fixed",
        }
    }

    const fn class(self) -> &'static str {
        match self {
            Self::New => "gu-change gu-change-new",
            Self::Improved => "gu-change gu-change-improved",
            Self::Fixed => "gu-change gu-change-fixed",
        }
    }
}

/// One change of a release: its kind and a plain sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub kind: ChangeKind,
    pub text: &'static str,
}

impl Change {
    #[must_use]
    pub const fn new(text: &'static str) -> Self {
        Self { kind: ChangeKind::New, text }
    }

    #[must_use]
    pub const fn improved(text: &'static str) -> Self {
        Self { kind: ChangeKind::Improved, text }
    }

    #[must_use]
    pub const fn fixed(text: &'static str) -> Self {
        Self { kind: ChangeKind::Fixed, text }
    }
}

/// A change as a list item: its label, then its sentence.
pub(crate) fn change_item(change: Change) -> impl IntoView {
    view! { <li><span class=change.kind.class()>{change.kind.label()}</span><span>{change.text}</span></li> }
}

/// A release: its version, its date (`YYYY-MM-DD`) and its changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdateRelease {
    pub version: &'static str,
    pub date: &'static str,
    pub changes: &'static [Change],
}

/// `version` is the app's, named in the header; `releases` (newest first) are the ones to tell about. With several, each is headed by its version.
/// `all_href`, a link to every release under them.
#[component]
pub fn UpdateNotice(version: &'static str, releases: Vec<UpdateRelease>, #[prop(optional, into)] all_href: Option<String>, on_close: Callback<()>) -> impl IntoView {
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
                                <ul>{release.changes.iter().copied().map(change_item).collect_view()}</ul>
                            </section>
                        }
                    })
                    .collect_view()}
            </div>
            {all_href.map(|href| view! { <a class="gu-update-all" href=href on:click=move |_| on_close.run(())>"All changes"</a> })}
        </aside>
    }
}

crate::css::sheet!("update_notice");

#[cfg(all(test, feature = "ssr"))]
mod render_tests {
    use super::*;
    use crate::test_support::html;

    const NEW: UpdateRelease = UpdateRelease { version: "1.1.0", date: "2026-02-01", changes: &[Change::new("Dark mode")] };
    const OLD: UpdateRelease = UpdateRelease { version: "1.0.1", date: "2026-01-01", changes: &[Change::improved("Faster search"), Change::fixed("Bigger icons")] };

    #[test]
    fn one_release_lists_its_changes_without_a_version_heading() {
        let page = html(|| view! { <UpdateNotice version="1.1.0" releases=vec![NEW] on_close=Callback::new(|()| ())/> });
        assert!(page.contains(r#"role="dialog""#), "{page}");
        assert!(page.contains(r#"class="gu-update-version">v"#), "{page}");
        assert!(page.contains("1.1.0</span>"), "{page}");
        assert!(page.contains(r#"<span class="gu-change gu-change-new">New</span><span>Dark mode</span>"#), "{page}");
        assert!(!page.contains("<h3"), "{page}");
    }

    #[test]
    fn several_releases_are_each_headed_by_their_version() {
        let page = html(|| view! { <UpdateNotice version="1.1.0" releases=vec![NEW, OLD] on_close=Callback::new(|()| ())/> });
        assert_eq!(page.matches("<h3").count(), 2, "{page}");
        assert!(page.contains(r#"<span class="gu-change gu-change-fixed">Fixed</span><span>Bigger icons</span>"#), "{page}");
    }
}
