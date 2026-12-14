//! What's new: on a visit after an update, the changes this browser has not
//! been told about yet. The last version it was told about is kept in its
//! local storage.

use glubus_ui::{UpdateNotice, UpdateRelease};
use leptos::prelude::*;

/// Every release, newest first; the first is the app's own version. Each
/// line says, in a player's words, what they can do now.
pub const RELEASES: &[UpdateRelease] = &[
    UpdateRelease {
        version: "0.2.1",
        changes: &[
            "The dice takes you to the item it picked and puts it in the spotlight.",
            "A shader's dye colors read at a glance in its card.",
        ],
    },
    UpdateRelease {
        version: "0.2.0",
        changes: &[
            "Filter shaders by up to two colors, or keep only those with an in-game effect.",
            "A shader's card shows its dye colors on plate, cloth and suit.",
            "Roll the dice in the item picker for a random pick that fits your filters.",
            "Random look dresses your guardian in random ornaments and one matching shader.",
            "Point at an item to see what it is, where it comes from and whether you own it.",
            "Season Pass rewards now name their season.",
        ],
    },
];

/// Where the browser keeps the last version it was told about.
#[cfg(feature = "hydrate")]
const SEEN_KEY: &str = "dfl:seen-version";

/// `major.minor.patch`, compared part by part.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
fn parse(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.trim().split('.').map(str::parse);
    let version = [
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    ];
    parts.next().is_none().then_some(version)
}

/// The releases newer than `seen`, newest first. Nothing on a first visit
/// (`None`) or for a value this site did not write: a newcomer has missed
/// nothing.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
fn unseen<'a>(releases: &'a [UpdateRelease], seen: Option<&str>) -> &'a [UpdateRelease] {
    let Some(seen) = seen.and_then(parse) else {
        return &[];
    };
    let newer = releases
        .iter()
        .take_while(|release| parse(release.version).is_some_and(|version| version > seen))
        .count();
    &releases[..newer]
}

/// The notice, once after an update. Shown, or on a first visit, the
/// browser keeps `version` as seen, so it does not come back.
#[component]
pub fn ChangelogNotice(version: &'static str) -> impl IntoView {
    let missed = RwSignal::new(Vec::<UpdateRelease>::new());
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let Some(storage) = leptos::prelude::window().local_storage().ok().flatten() else {
            return;
        };
        let seen = storage.get_item(SEEN_KEY).ok().flatten();
        if seen.as_deref() == Some(version) {
            return;
        }
        missed.set(unseen(RELEASES, seen.as_deref()).to_vec());
        // Storage full or refused: the notice shows again next visit.
        let _ = storage.set_item(SEEN_KEY, version);
    });
    let close = Callback::new(move |()| missed.set(Vec::new()));
    move || {
        let releases = missed.get();
        (!releases.is_empty()).then(|| view! { <UpdateNotice version releases on_close=close/> })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASES: &[UpdateRelease] = &[
        UpdateRelease {
            version: "1.10.0",
            changes: &["c"],
        },
        UpdateRelease {
            version: "1.2.0",
            changes: &["b"],
        },
        UpdateRelease {
            version: "1.1.0",
            changes: &["a"],
        },
    ];

    fn versions(releases: &[UpdateRelease]) -> Vec<&str> {
        releases.iter().map(|release| release.version).collect()
    }

    #[test]
    fn only_the_releases_after_the_last_seen_one_are_shown() {
        assert_eq!(
            versions(unseen(RELEASES, Some("1.1.0"))),
            ["1.10.0", "1.2.0"]
        );
        assert_eq!(versions(unseen(RELEASES, Some("1.2.0"))), ["1.10.0"]);
    }

    #[test]
    fn versions_compare_by_number_not_by_text() {
        assert_eq!(versions(unseen(RELEASES, Some("1.9.0"))), ["1.10.0"]);
    }

    #[test]
    fn nothing_is_shown_once_up_to_date_or_ahead() {
        assert!(unseen(RELEASES, Some("1.10.0")).is_empty());
        assert!(unseen(RELEASES, Some("2.0.0")).is_empty());
    }

    #[test]
    fn a_first_visit_or_a_foreign_value_shows_nothing() {
        assert!(unseen(RELEASES, None).is_empty());
        assert!(unseen(RELEASES, Some("yesterday")).is_empty());
        assert!(unseen(RELEASES, Some("1.2")).is_empty());
    }

    #[test]
    fn the_releases_run_newest_first() {
        let parsed: Vec<_> = super::RELEASES
            .iter()
            .map(|release| parse(release.version).expect("a version"))
            .collect();
        assert!(
            parsed.windows(2).all(|pair| pair[0] > pair[1]),
            "{parsed:?}"
        );
    }
}
