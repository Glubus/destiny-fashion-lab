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
//!    to `SHORT` characters must be a whole word; this is what keeps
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
//!    `COMPACT_MIN` characters are left to the first pass, where a whole
//!    word is required; two letters pulled together are too little to go on.
//!
//! `data/banned/allow.txt` keeps out entries that are everyday words in
//! another language of the set, one line each with a comment saying why; the
//! file also holds the policy notes. The list of entries it keeps out is
//! deliberately short.
//!

mod fold;
mod lists;
mod matcher;
#[cfg(test)]
mod tests;

use std::sync::LazyLock;

use matcher::Matcher;

/// Why a text is refused: it holds a banned word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Banned;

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
