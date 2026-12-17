//! What's new: on a visit after an update, the changes this browser has not
//! been told about yet. The last version it was told about is kept in its
//! local storage.

use glubus_ui::{Change, Page, PageHead, ReleaseNotes, UpdateNotice, UpdateRelease};
use leptos::prelude::*;
use leptos_meta::{Meta, Title};

/// Every release, newest first; the first is the app's own version. Each
/// change is a plain sentence about what a player sees.
pub const RELEASES: &[UpdateRelease] = &[
    UpdateRelease {
        version: "0.4.0",
        date: "2026-12-17",
        changes: &[
            Change::new("Like a shared outfit, and see how many others did."),
            Change::new(
                "Comment under a shared outfit: the newest first, and its author or the outfit's creator can delete a comment. Sign in with Bungie to write one.",
            ),
            Change::new(
                "Give an outfit up to 8 tags of your own, then open the gallery on a tag to see the outfits that carry it.",
            ),
            Change::new("The gallery keeps a tag filter in its order, class and page links."),
        ],
    },
    UpdateRelease {
        version: "0.3.0",
        date: "2026-12-16",
        changes: &[
            Change::new(
                "Actions > Import from DIM: paste a DIM loadout link (a dim.gg share, or the link DIM's Share gives) to load its armor, ornaments and shaders into the editor.",
            ),
            Change::new(
                "Actions > Export to DIM opens an outfit's ornaments and shaders in DIM as a loadout.",
            ),
            Change::new(
                "Actions > Set on one of your loadouts: put an outfit on what a character has equipped, or save it into one of its in-game loadouts (it equips the loadout, wears the outfit and saves it back into the same slot). Replaces \"Wear in game\". Sign in with Bungie first.",
            ),
            Change::new(
                "Open an in-game loadout in the editor straight from DIM, and see which pieces of a look you own.",
            ),
            Change::new(
                "A button next to the dice switches between the male and the female body, keeping the outfit.",
            ),
            Change::improved(
                "Changing the page of the item picker keeps the list on screen instead of emptying it.",
            ),
            Change::improved("Signing in with Bungie brings you back to the page you were on."),
        ],
    },
    UpdateRelease {
        version: "0.2.3",
        date: "2026-12-14",
        changes: &[
            Change::improved("Outfits load faster, most of all on phones."),
            Change::new(
                "On a phone, the arrow next to the tabs hides the panel so the viewer gets the whole screen.",
            ),
        ],
    },
    UpdateRelease {
        version: "0.2.2",
        date: "2026-12-14",
        changes: &[
            Change::new("A Changelog page, linked from the top bar."),
            Change::fixed("Armor cards no longer overflow when you don't own a piece."),
        ],
    },
    UpdateRelease {
        version: "0.2.1",
        date: "2026-12-14",
        changes: &[
            Change::improved(
                "The dice now opens the page of the item it picked and highlights it.",
            ),
            Change::improved("Bigger dye colors in the shader card."),
        ],
    },
    UpdateRelease {
        version: "0.2.0",
        date: "2026-12-14",
        changes: &[
            Change::new("Filter shaders by color. Pick two colors to find shaders that use both."),
            Change::new("Filter shaders by in-game effect."),
            Change::new(
                "Dice button in the item picker, and a Random look button for the whole outfit.",
            ),
            Change::new("Hover any item to see where it drops and whether you own it."),
            Change::improved("Season Pass rewards now say which season they're from."),
        ],
    },
];

/// A release's date (`YYYY-MM-DD`) in words: "December 14, 2026". Any other
/// text is shown as it is.
fn release_date(iso: &str) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let mut parts = iso.split('-');
    let (Some(year), Some(month), Some(day), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return iso.to_owned();
    };
    let month = month
        .parse::<usize>()
        .ok()
        .and_then(|month| MONTHS.get(month.checked_sub(1)?));
    match (month, day.parse::<u8>()) {
        (Some(month), Ok(day)) => format!("{month} {day}, {year}"),
        _ => iso.to_owned(),
    }
}

/// `/changelog`: every release, newest first.
#[component]
pub fn ChangelogPage() -> impl IntoView {
    view! {
        <Title text="Changelog — Destiny Fashion Lab"/>
        <Meta property="og:title" content="Changelog — Destiny Fashion Lab"/>
        <Page class="changelog">
            <PageHead title="Changelog"/>
            <ReleaseNotes releases=RELEASES.to_vec() date=release_date/>
        </Page>
    }
}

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
        (!releases.is_empty()).then(
            || view! { <UpdateNotice version releases all_href="/changelog" on_close=close/> },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASES: &[UpdateRelease] = &[
        UpdateRelease {
            version: "1.10.0",
            date: "2026-03-01",
            changes: &[Change::new("c")],
        },
        UpdateRelease {
            version: "1.2.0",
            date: "2026-02-01",
            changes: &[Change::new("b")],
        },
        UpdateRelease {
            version: "1.1.0",
            date: "2026-01-01",
            changes: &[Change::new("a")],
        },
    ];

    #[test]
    fn a_release_date_reads_as_words() {
        assert_eq!(release_date("2026-12-14"), "December 14, 2026");
        assert_eq!(release_date("2026-01-05"), "January 5, 2026");
        assert_eq!(release_date("2026-13-01"), "2026-13-01");
        assert_eq!(release_date("soon"), "soon");
    }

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
