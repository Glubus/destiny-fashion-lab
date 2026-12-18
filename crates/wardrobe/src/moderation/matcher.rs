//! The matcher: the entries of the lists, sorted into how each is looked for.

use std::collections::HashSet;

use super::{
    fold::{canonical_tokens, compact_map, folded, unspaced_script, words_of},
    lists::{ALLOWED, LISTS},
};

/// Entries of one word up to this many characters must be whole words: a
/// shorter fragment inside a word is too ambiguous to refuse.
const SHORT: usize = 4;
/// Shortest entry the separator-removed pass looks for.
const COMPACT_MIN: usize = 3;

pub(super) struct Matcher {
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
    pub(super) fn built() -> Self {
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

    pub(super) fn matches(&self, text: &str) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;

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
