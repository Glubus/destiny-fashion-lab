//! Folding of a text before it is compared: case, accents, leetspeak,
//! zero-width characters.

/// The characters of `text` after folding, before words are cut.
pub(super) fn folded(text: &str) -> Vec<char> {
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
pub(super) fn words_of(folded: &[char]) -> Vec<String> {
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

pub(super) fn canonical_tokens(text: &str) -> Vec<String> {
    words_of(&folded(text))
}

pub(super) fn canonical_phrase(text: &str) -> String {
    canonical_tokens(text).join(" ")
}

/// The folded characters that are letters or digits, each with its place in
/// `folded`.
pub(super) fn compact_map(folded: &[char]) -> (String, Vec<usize>) {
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
pub(super) fn unspaced_script(word: &str) -> bool {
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
