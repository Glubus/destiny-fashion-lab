use super::*;
use super::{
    fold::{canonical_phrase, canonical_tokens},
    lists::{ALLOWED, LISTS, allow_list},
};

/// The entries the matcher keeps, as `(language, entry)`; allow-listed
/// entries are left out. For the tests that every kept entry is refused.
fn kept_entries() -> Vec<(&'static str, &'static str)> {
    LISTS
        .iter()
        .flat_map(|(lang, text)| {
            text.lines()
                .map(str::trim)
                .filter(|entry| {
                    // An entry with no letter or digit is a symbol, not a
                    // word: nothing to look for.
                    !entry.is_empty()
                        && !canonical_tokens(entry).is_empty()
                        && !ALLOWED.contains(&canonical_phrase(entry))
                })
                .map(move |entry| (*lang, entry))
        })
        .collect()
}

/// Ordinary words that merely hold a short entry, or are everyday words
/// in a language of the set: none may be refused.
const BENIGN: &[&str] = &[
    "classic",
    "assassin",
    "cocktail",
    "title",
    "Scunthorpe",
    "Essex",
    "analysis",
    "assume",
    "bass",
    "class",
    "glass",
    "pass",
    "mass",
    "compass",
    "document",
    "cumulative",
    "grape",
    "constitution",
    "scrap",
    "cup",
    "peacock",
    "gift",
    "mist",
    "chat",
    "coin",
    "pain",
    "tour",
    "come",
    "cane",
    "gatto",
    "sole",
    "terra",
    "anno",
    "cena",
    "sera",
    "ano",
    "pinto",
    "kot",
    "pies",
    "tuli",
    "vesi",
    "tag",
    "nacht",
    "sonne",
    "fille",
    "grand",
    "petit",
    "beau",
];

#[test]
fn every_kept_entry_is_refused_as_a_whole_text() {
    for (language, entry) in kept_entries() {
        assert!(
            !is_clean(entry),
            "an entry of the {language} list is not refused ({:?})",
            entry.chars().count()
        );
    }
}

#[test]
fn everyday_words_are_clean() {
    let dirty: Vec<&str> = BENIGN
        .iter()
        .copied()
        .filter(|word| !is_clean(word))
        .collect();
    assert!(dirty.is_empty(), "everyday words refused: {dirty:?}");
}

#[test]
fn an_allow_list_of_everyday_words_is_kept_out() {
    // The file exists and parses; each line it keeps out is clean.
    for line in allow_list().lines().map(str::trim) {
        if !line.is_empty() && !line.starts_with('#') {
            assert!(is_clean(line), "an allowed word is not clean");
        }
    }
}

#[test]
fn case_and_accents_do_not_help() {
    for (language, entry) in kept_entries().into_iter().step_by(97) {
        let upper = entry.to_uppercase();
        assert!(
            !is_clean(&upper),
            "an entry of the {language} list passes uppercased"
        );
        let accented: String = entry
            .chars()
            .map(|c| match c.to_ascii_lowercase() {
                'a' => 'á',
                'e' => 'é',
                'i' => 'í',
                'o' => 'ó',
                'u' => 'ú',
                'c' => 'ç',
                'n' => 'ñ',
                other => other,
            })
            .collect();
        assert!(
            !is_clean(&accented),
            "an entry of the {language} list passes with accents"
        );
    }
}

#[test]
fn separators_do_not_help() {
    for (language, entry) in kept_entries().into_iter().step_by(89) {
        let spaced = entry
            .chars()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join("-");
        assert!(
            !is_clean(&spaced),
            "an entry of the {language} list passes with separators"
        );
    }
}

#[test]
fn leetspeak_does_not_help() {
    for (language, entry) in kept_entries().into_iter().step_by(83) {
        let leeted: String = entry
            .chars()
            .map(|c| match c.to_ascii_lowercase() {
                'o' => '0',
                'i' => '1',
                'e' => '3',
                'a' => '4',
                's' => '5',
                't' => '7',
                'b' => '8',
                'g' => '9',
                other => other,
            })
            .collect();
        assert!(
            !is_clean(&leeted),
            "an entry of the {language} list passes in leetspeak"
        );
    }
}

#[test]
fn a_word_split_by_zero_width_characters_is_refused() {
    for (language, entry) in kept_entries().into_iter().step_by(101) {
        let hidden = entry
            .chars()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join("\u{200b}");
        assert!(
            !is_clean(&hidden),
            "an entry of the {language} list passes with zero-width characters"
        );
    }
}
