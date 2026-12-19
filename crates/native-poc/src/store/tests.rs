use super::disk::{Store, extension, key};
use super::icon_url;
use viewer::DownloadStore;

fn temp_store(name: &str) -> (std::path::PathBuf, std::sync::Arc<Store>) {
    let dir = std::env::temp_dir().join(format!("dfl-store-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = Store::open(&dir, false).expect("the store opens");
    (dir, store)
}

#[test]
fn a_write_is_a_read_next_time_and_one_file() {
    let (dir, store) = temp_store("roundtrip");
    let url = "https://example.test/cdn/common/icons/gear_helm.png";
    assert!(store.read(url).is_none());
    store.write(url, b"PNG bytes");
    assert_eq!(store.read(url).as_deref(), Some(&b"PNG bytes"[..]));
    let (files, bytes) = store.usage().expect("the store is readable");
    assert_eq!((files, bytes), (1, 9));
    assert_eq!(store.read(url).as_deref(), Some(&b"PNG bytes"[..]));
    assert_eq!(
        store.usage().expect("readable").0,
        1,
        "a hit writes nothing"
    );
    assert_eq!(
        store
            .path(url)
            .extension()
            .and_then(std::ffi::OsStr::to_str),
        Some(extension(url)),
        "the icon keeps its name"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_offline_store_refuses_a_miss_and_serves_a_hit() {
    let (dir, store) = temp_store("offline");
    store.write("https://example.test/a", b"a");
    let offline = Store::open(&dir, true).expect("the store opens");
    assert_eq!(
        offline.read("https://example.test/a").as_deref(),
        Some(&b"a"[..])
    );
    assert!(offline.read("https://example.test/b").is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_icon_is_the_sites_copy_or_bungies_placeholder() {
    assert_eq!(
        icon_url(
            "https://d2fl.prism.am",
            "/common/destiny2_content/icons/a.png"
        )
        .as_deref(),
        Some("https://d2fl.prism.am/cdn/common/destiny2_content/icons/a.png")
    );
    assert_eq!(
        icon_url("https://d2fl.prism.am", "/img/placeholder.png").as_deref(),
        Some("https://www.bungie.net/img/placeholder.png")
    );
    assert_eq!(icon_url("https://d2fl.prism.am", ""), None);
}

#[test]
fn keys_are_stable_distinct_and_path_shaped() {
    let one = key("https://example.test/cdn/a");
    assert_eq!(one, key("https://example.test/cdn/a"));
    assert_ne!(one, key("https://example.test/cdn/b"));
    assert_eq!(one.len(), 32);
    assert_eq!(extension("https://x/y/icon.webp?x=1"), "webp");
    assert_eq!(extension("https://x/y/noext"), "bin");
    assert_eq!(extension("https://x/y/"), "bin");
}
