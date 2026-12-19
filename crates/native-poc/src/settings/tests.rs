//! Tests of the settings panel state.

use super::format::clock;
use super::preferences::yes;
use super::{Category, Preferences, Progress, Settings, StoreInfo, bytes, target};
use crate::store::Store;
use viewer::DownloadStore as _;

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("dfl-settings-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_url_falls_into_its_category() {
    assert_eq!(
        Category::of(Some("https://x/api/items/1")),
        Category::Catalog
    );
    assert_eq!(
        Category::of(Some("https://x/api/manifest")),
        Category::Catalog
    );
    assert_eq!(
        Category::of(Some(
            "https://x/cdn/bundle?files=common/destiny2_content/geometry/gear/a.js"
        )),
        Category::Gear
    );
    assert_eq!(
        Category::of(Some(
            "https://x/common/destiny2_content/geometry/platform/mobile/geometry/a.tgxm"
        )),
        Category::Meshes
    );
    assert_eq!(
        Category::of(Some(
            "https://x/common/destiny2_content/geometry/platform/mobile/textures/a.tgxm.bin"
        )),
        Category::Textures
    );
    assert_eq!(
        Category::of(Some("https://x/cdn/common/destiny2_content/icons/a.jpg")),
        Category::Icons
    );
    assert_eq!(
        Category::of(Some(
            "https://x/common/destiny_content/animations/destiny_player_skeleton.js"
        )),
        Category::Rig
    );
    assert_eq!(Category::of(None), Category::Other);
}

#[test]
fn a_store_reads_its_files_into_categories() {
    let dir = temp("store");
    let store = Store::open(&dir, false).expect("the store opens");
    store.write("https://x/api/items/1", b"{}");
    store.write(
        "https://x/cdn/common/destiny2_content/icons/a.jpg",
        b"icon!",
    );
    store.write(
        "https://x/cdn/bundle?files=common/destiny2_content/geometry/gear/a.js",
        b"gear",
    );
    let info = StoreInfo::read(&store).expect("the store reads");
    assert_eq!((info.files, info.bytes), (3, 11));
    assert_eq!(
        info.categories,
        vec![
            (Category::Catalog, 1, 2),
            (Category::Icons, 1, 5),
            (Category::Gear, 1, 4),
        ]
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn opening_the_panel_is_one_directory_walk_and_no_network() {
    let dir = temp("open");
    let store = Store::open(&dir, false).expect("the store opens");
    store.write("https://x/api/items/1", b"{}");
    let settings = Settings::open(&store, None, Preferences::default());
    assert_eq!(settings.store.files, 1);
    assert_eq!(settings.catalog.local, "none");
    assert_eq!(settings.catalog.entries, 0);
    assert!(!settings.catalog.offline);
    assert!(settings.prefs.auto_check);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_preferences_round_trip_and_default_to_checking() {
    let dir = temp("prefs");
    assert!(Preferences::load(&dir).auto_check);
    Preferences { auto_check: false }
        .save(&dir)
        .expect("the preferences save");
    assert!(!Preferences::load(&dir).auto_check);
    assert!(yes());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn progress_lines_are_numbers() {
    let progress = Progress {
        queued: 60,
        done: 12,
        skipped: 5,
        failed: 1,
        bytes: 3_456_789,
        current: "Helmet".to_owned(),
        error: None,
        phase: super::Phase::Running,
    };
    assert_eq!(progress.line(), "12 / 60 · 3.3 MiB · 5 skipped · 1 failed");
    assert!((progress.fraction() - 0.2).abs() < 1e-6);
    assert_eq!(bytes(0), "0 B");
    assert_eq!(bytes(1023), "1023 B");
    assert_eq!(bytes(1024), "1.0 KiB");
    assert_eq!(bytes(1_048_576), "1.0 MiB");
    assert_eq!(clock().len(), 12, "HH:MM:SS UTC");
    assert!(target().contains(' '));
}
