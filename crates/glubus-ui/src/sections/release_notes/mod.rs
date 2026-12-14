//! `ReleaseNotes`: every release on a timeline, newest first: its version, its date and what it changed.

use crate::UpdateRelease;
use crate::feedback::update_notice::change_item;
use leptos::prelude::*;

/// `releases` newest first, `date` turning a release's date (`YYYY-MM-DD`) into words. The newest is marked "Latest".
#[component]
pub fn ReleaseNotes(releases: Vec<UpdateRelease>, date: fn(&str) -> String) -> impl IntoView {
    view! {
        <ol class="gu-releases">
            {releases
                .into_iter()
                .enumerate()
                .map(|(index, release)| {
                    view! {
                        <li class="gu-release" class:gu-release-latest=index == 0>
                            <div class="gu-release-head">
                                <h2>"v"{release.version}</h2>
                                {(index == 0).then(|| view! { <span class="gu-release-tag">"Latest"</span> })}
                                <time datetime=release.date>{date(release.date)}</time>
                            </div>
                            <ul>{release.changes.iter().copied().map(change_item).collect_view()}</ul>
                        </li>
                    }
                })
                .collect_view()}
        </ol>
    }
}

crate::css::sheet!("release_notes");

#[cfg(all(test, feature = "ssr"))]
mod render_tests {
    use super::*;
    use crate::Change;
    use crate::test_support::html;

    #[test]
    fn only_the_newest_release_is_marked_latest() {
        const NEW: UpdateRelease = UpdateRelease { version: "1.1.0", date: "2026-02-01", changes: &[Change::new("Dark mode")] };
        const OLD: UpdateRelease = UpdateRelease { version: "1.0.0", date: "2026-01-01", changes: &[Change::fixed("First")] };
        let releases = vec![NEW, OLD];
        let page = html(|| view! { <ReleaseNotes releases date=|iso| format!("on {iso}")/> });
        assert_eq!(page.matches("Latest").count(), 1, "{page}");
        assert!(page.find("1.1.0") < page.find("1.0.0"), "{page}");
        assert!(page.contains(r#"datetime="2026-02-01""#), "{page}");
        assert!(page.contains("on 2026-01-01"), "{page}");
    }
}
