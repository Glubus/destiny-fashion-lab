//! The banned words of the social side, in every language this site speaks.
//!
//! The lists are vendored from the public LDNOOBW project (see
//! `data/banned/NOTICE.md`), one entry a line. A tag or a comment is refused
//! when [`is_clean`] says it is not clean. The matcher is built once, on the
//! first refusal decided.
//!
//! # Policy
//!
//! Text is folded before it is compared: lowercased, common accents of the
//! Latin and Greek alphabets stripped, and the usual leetspeak characters
//! read as the letters they stand for (`0` is `o`, `@` is `a`, and so on).
//! Two passes follow:
//!
//! 1. **Whole words.** The folded text is split into words at every
//!    character that is not a letter or a digit. An entry of one word of up
//!    to [`SHORT`] characters must be a whole word; this is what keeps
//!    ordinary words that merely contain a short entry (`classic`,
//!    `assassin`, `Scunthorpe`) clean. An entry of one longer word may be a
//!    part of a word (`assassinate`), and an entry of several words must be
//!    a run of whole words. Entries written in a script that does not put
//!    spaces between its words (CJK, Thai, ...) are matched as parts of the
//!    text, since words have no boundary to check.
//! 2. **Separators removed.** The text is folded again with every separator
//!    dropped (spaces, `-`, `_`, `.`, zero-width characters, ...), and each
//!    entry is looked for there. A hit counts only when its characters did
//!    **not** sit next to each other in the text: a hit assembled from
//!    characters the text kept apart is an evasion (`f u c k`, `f-u-c-k`,
//!    `f.u.c.k`) and is refused. A hit that was contiguous is the first
//!    pass's to judge, so `Scunthorpe` stays clean. Entries shorter than
//!    [`COMPACT_MIN`] characters are left to the first pass, where a whole
//!    word is required; two letters pulled together are too little to go on.
//!
//! `data/banned/allow.txt` keeps out entries that are everyday words in
//! another language of the set, one line each with a comment saying why; the
//! file also holds the policy notes. The list of entries it keeps out is
//! deliberately short.
//!
//! The matcher never borrows from the text it checks: it answers
//! [`Banned`] and nothing else, so the server never repeats what it refused.

use std::collections::HashSet;
use std::sync::LazyLock;

/// Entries of one word up to this many characters must be whole words: a
/// shorter fragment inside a word is too ambiguous to refuse.
const SHORT: usize = 4;
/// Shortest entry the separator-removed pass looks for.
const COMPACT_MIN: usize = 3;

/// Why a text is refused: it holds a banned word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Banned;

/// The body of every list, each with the language it is for.
macro_rules! lists {
    ($($lang:literal),* $(,)?) => {
        [$(($lang, include_str!(concat!("../data/banned/", $lang, ".txt")))),*]
    };
}

/// The lists, by the language of the file they come from.
static LISTS: [(&str, &str); 28] = lists!(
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
static ALLOWED: LazyLock<HashSet<String>> = LazyLock::new(|| {
    allow_list()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(canonical_phrase)
        .filter(|phrase| !phrase.is_empty())
        .collect()
});

/// The matcher, built once.
static MATCHER: LazyLock<Matcher> = LazyLock::new(Matcher::built);

/// Whether `text` holds no banned word.
#[must_use]
pub fn is_clean(text: &str) -> bool {
    !MATCHER.matches(text)
}

/// `Ok(())` when `text` holds no banned word, else [`Banned`].
///
/// # Errors
/// [`Banned`] when the text holds an entry of the lists.
pub fn check(text: &str) -> Result<(), Banned> {
    if is_clean(text) { Ok(()) } else { Err(Banned) }
}

/// `data/banned/allow.txt`.
fn allow_list() -> &'static str {
    include_str!("../data/banned/allow.txt")
}

/// The entries the matcher keeps, as `(language, entry)`; allow-listed
/// entries are left out. For the tests that every kept entry is refused.
#[cfg(test)]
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

struct Matcher {
    /// One-word entries up to [`SHORT`] characters: a whole word only.
    short: HashSet<String>,
    /// One-word entries longer than [`SHORT`]: a part of a word is enough.
    long: Vec<String>,
    /// Entries of several words, with the spaces that must surround them.
    phrases: Vec<String>,
    /// Every entry's characters with the separators dropped, and how many
    /// characters that is.
    compact: Vec<(String, usize)>,
    /// [`ALLOWED`], kept for the tests that check what is left out.
    #[cfg(test)]
    allowed: HashSet<String>,
}

impl Matcher {
    fn built() -> Self {
        let mut matcher = Self {
            short: HashSet::new(),
            long: Vec::new(),
            phrases: Vec::new(),
            compact: Vec::new(),
            #[cfg(test)]
            allowed: ALLOWED.clone(),
        };
        let allowed = &*ALLOWED;
        for (_, text) in &LISTS {
            for entry in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
                let words = canonical_tokens(entry);
                if words.is_empty() {
                    continue;
                }
                let phrase = words.join(" ");
                if allowed.contains(&phrase) {
                    continue;
                }
                let (compact, positions) = compact_map(&folded(entry));
                debug_assert_eq!(compact.chars().count(), positions.len());
                // Scripts without spaces have no whole word to find, so even
                // one or two of their characters are worth looking for with
                // the separators gone.
                if compact.chars().count() >= COMPACT_MIN || unspaced_script(&phrase) {
                    matcher.compact.push((compact, positions.len()));
                }
                if words.len() > 1 {
                    matcher.phrases.push(format!(" {phrase} "));
                } else if unspaced_script(&words[0]) || words[0].chars().count() > SHORT {
                    matcher.long.push(words[0].clone());
                } else {
                    matcher.short.insert(words[0].clone());
                }
            }
        }
        // The same entry can sit in more than one list.
        matcher.long.sort_unstable();
        matcher.long.dedup();
        matcher.phrases.sort_unstable();
        matcher.phrases.dedup();
        matcher.compact.sort_unstable();
        matcher.compact.dedup();
        matcher
    }

    fn matches(&self, text: &str) -> bool {
        let folded = folded(text);
        let words = words_of(&folded);
        if self.matches_words(&words) {
            return true;
        }
        let (compact, positions) = compact_map(&folded);
        self.matches_compact(&compact, &positions)
    }

    fn matches_words(&self, words: &[String]) -> bool {
        if words.is_empty() {
            return false;
        }
        if words.iter().any(|word| self.short.contains(word)) {
            return true;
        }
        if !self.long.is_empty() {
            for word in words {
                if self.long.iter().any(|entry| word.contains(entry)) {
                    return true;
                }
            }
        }
        if !self.phrases.is_empty() {
            let padded = format!(" {} ", words.join(" "));
            if self.phrases.iter().any(|phrase| padded.contains(phrase)) {
                return true;
            }
        }
        false
    }

    fn matches_compact(&self, text: &str, positions: &[usize]) -> bool {
        self.compact.iter().any(|(entry, len)| {
            text.match_indices(entry.as_str()).any(|(offset, _)| {
                let start = text[..offset].chars().count();
                let end = start + len - 1;
                positions[end] - positions[start] != len - 1
            })
        })
    }
}

/// The characters of `text` after folding, before words are cut.
fn folded(text: &str) -> Vec<char> {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !matches!(c, '\u{0300}'..='\u{036F}'))
        .map(fold_char)
        .map(leet)
        .map(|c| {
            if c == '\u{200b}' || c == '\u{200c}' || c == '\u{200d}' || c == '\u{feff}' {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// `text` folded into the words the first pass compares.
fn words_of(folded: &[char]) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    for &c in folded {
        if c.is_alphanumeric() {
            word.push(c);
        } else if !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

fn canonical_tokens(text: &str) -> Vec<String> {
    words_of(&folded(text))
}

fn canonical_phrase(text: &str) -> String {
    canonical_tokens(text).join(" ")
}

/// The folded characters that are letters or digits, each with its place in
/// `folded`.
fn compact_map(folded: &[char]) -> (String, Vec<usize>) {
    let mut chars = String::with_capacity(folded.len());
    let mut positions = Vec::with_capacity(folded.len());
    for (position, &c) in folded.iter().enumerate() {
        if c.is_alphanumeric() {
            chars.push(c);
            positions.push(position);
        }
    }
    (chars, positions)
}

/// Letters of the Latin, Greek and Cyrillic alphabets that fold onto a plain
/// letter; one character to one character, so positions stay comparable.
fn fold_char(c: char) -> char {
    match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' | 'ð' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ō' | 'ŏ' | 'ő' | 'ø' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' | 'ŧ' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        'ά' => 'α',
        'έ' => 'ε',
        'ή' | 'η' => 'η',
        'ί' | 'ϊ' | 'ΐ' => 'ι',
        'ό' => 'ο',
        'ύ' | 'ϋ' | 'ΰ' => 'υ',
        'ώ' => 'ω',
        other => other,
    }
}

/// The characters people use for letters to get past a list.
fn leet(c: char) -> char {
    match c {
        '0' => 'o',
        '1' => 'i',
        '3' => 'e',
        '4' => 'a',
        '5' => 's',
        '7' => 't',
        '8' => 'b',
        '9' => 'g',
        '@' => 'a',
        '$' => 's',
        '!' => 'i',
        '|' => 'l',
        other => other,
    }
}

/// Whether `word` is written in a script that does not separate words with
/// spaces, where a part of the text is a match.
fn unspaced_script(word: &str) -> bool {
    word.chars().any(|c| {
        matches!(c as u32,
            0x0E00..=0x0E7F // Thai
            | 0x0E80..=0x0EFF // Lao
            | 0x1000..=0x109F // Myanmar
            | 0x1780..=0x17FF // Khmer
            | 0x2E80..=0x2EFF // CJK radicals
            | 0x3000..=0x303F // CJK punctuation
            | 0x3040..=0x30FF // Hiragana, Katakana
            | 0x31F0..=0x31FF // Katakana phonetics
            | 0x3400..=0x4DBF // CJK extension A
            | 0x4E00..=0x9FFF // CJK unified
            | 0xA000..=0xA48F // Yi
            | 0xAC00..=0xD7AF // Hangul
            | 0xF900..=0xFAFF // CJK compatibility
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn the_allow_list_names_what_build_kept_out() {
        let matcher = Matcher::built();
        for phrase in matcher.allowed.iter() {
            assert!(
                !matcher.short.contains(phrase)
                    && !matcher.long.contains(phrase)
                    && !matcher.phrases.iter().any(|kept| kept.trim() == phrase),
                "an allowed word is still in the matcher"
            );
        }
    }
}
