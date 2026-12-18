//! The vendored lists of banned words, and the entries kept out of them.

use std::{collections::HashSet, sync::LazyLock};

use super::fold::canonical_phrase;

/// The body of every list, each with the language it is for.
macro_rules! lists {
    ($($lang:literal),* $(,)?) => {
        [$(($lang, include_str!(concat!("../../data/banned/", $lang, ".txt")))),*]
    };
}

/// The lists, by the language of the file they come from.
pub(super) static LISTS: [(&str, &str); 28] = lists!(
    "ar",
    "cs",
    "da",
    "de",
    "en",
    "eo",
    "es",
    "fa",
    "fi",
    "fil",
    "fr",
    "fr-CA-u-sd-caqc",
    "hi",
    "hu",
    "it",
    "ja",
    "kab",
    "ko",
    "nl",
    "no",
    "pl",
    "pt",
    "ru",
    "sv",
    "th",
    "tlh",
    "tr",
    "zh",
);

/// The entries `data/banned/allow.txt` keeps out: canonical phrases.
pub(super) static ALLOWED: LazyLock<HashSet<String>> = LazyLock::new(|| {
    allow_list()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(canonical_phrase)
        .filter(|phrase| !phrase.is_empty())
        .collect()
});

/// `data/banned/allow.txt`.
pub(super) fn allow_list() -> &'static str {
    include_str!("../../data/banned/allow.txt")
}
