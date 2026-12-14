#[cfg(any(feature = "hydrate", test))]
use super::RENDER_VERSION;
use crate::core::outfit::Payload;

/// What a render of `payload` is kept under: the render version, then a hash
/// of the outfit (so a loadout whose fashion changed has a new key).
#[cfg(any(feature = "hydrate", test))]
pub(super) fn cache_key(payload: &Payload) -> String {
    format!("{}{:016x}", key_prefix(), outfit_hash(payload))
}

pub(super) fn outfit_hash(payload: &Payload) -> u64 {
    let outfit = serde_json::to_string(payload).expect("an outfit is JSON");
    fnv1a(outfit.as_bytes())
}

#[cfg(any(feature = "hydrate", test))]
fn key_prefix() -> String {
    format!("r{RENDER_VERSION}-")
}

/// FNV-1a, 64 bits: the same on every build, unlike `DefaultHasher`.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The kept pictures to delete, from their addresses (oldest first, the key
/// is the last path segment): those of another render version, then the
/// oldest ones beyond `max`.
#[cfg(any(feature = "hydrate", test))]
pub(super) fn stale_entries(urls: &[String], max: usize) -> Vec<&str> {
    let prefix = key_prefix();
    let (current, old): (Vec<&str>, Vec<&str>) = urls.iter().map(String::as_str).partition(|url| {
        url.rsplit('/')
            .next()
            .is_some_and(|key| key.starts_with(&prefix))
    });
    let excess = current.len().saturating_sub(max);
    old.into_iter()
        .chain(current.into_iter().take(excess))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::thumbnails::fixtures::{BASE, outfit};

    #[test]
    fn the_same_outfit_has_the_same_key() {
        let key = cache_key(&outfit(BASE));
        assert_eq!(key, cache_key(&outfit(BASE)));
        assert!(key.starts_with(&key_prefix()));
        // 64 bits of hash after the version.
        assert_eq!(key.len(), key_prefix().len() + 16);
    }

    #[test]
    fn a_changed_fashion_has_a_new_key() {
        let key = cache_key(&outfit(BASE));
        for changed in [
            r#"{"v":1,"class":"titan","body":"female","slots":{"helmet":{"item":1,"shader":10}}}"#,
            r#"{"v":1,"class":"titan","body":"female","slots":{"helmet":{"item":1,"shader":9,"ornament":4}}}"#,
            r#"{"v":1,"class":"titan","body":"male","slots":{"helmet":{"item":1,"shader":9}}}"#,
            r#"{"v":1,"class":"hunter","body":"female","slots":{"helmet":{"item":1,"shader":9}}}"#,
            r#"{"v":1,"class":"titan","body":"female","slots":{"helmet":{"item":1,"shader":9}},"weapon":{"item":5}}"#,
        ] {
            assert_ne!(key, cache_key(&outfit(changed)), "{changed}");
        }
    }

    #[test]
    fn the_hash_is_fnv_1a() {
        // Published test vectors of 64-bit FNV-1a.
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn pruning_drops_other_versions_then_the_oldest() {
        let current = key_prefix();
        let urls: Vec<String> = [
            "https://x/loadout-render/r0-aaaa".to_owned(),
            format!("https://x/loadout-render/{current}1"),
            format!("https://x/loadout-render/{current}2"),
            format!("https://x/loadout-render/{current}3"),
        ]
        .into();
        assert_eq!(stale_entries(&urls, 3), [urls[0].as_str()]);
        assert_eq!(
            stale_entries(&urls, 2),
            [urls[0].as_str(), urls[1].as_str()]
        );
        assert!(stale_entries(&urls[1..], 3).is_empty());
    }
}
