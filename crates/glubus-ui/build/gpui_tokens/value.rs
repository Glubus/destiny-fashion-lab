//! Reads a CSS value as a colour, a length or a number.

use std::collections::HashMap;

/// A colour in the sheet's own terms, alpha included.
pub(super) type Color = (f32, f32, f32, f32);

/// A theme token's value as a colour: only a value that *is* a colour counts
/// (a shadow or a gradient that happens to contain one is not the token's
/// meaning).
pub(super) fn token_color(value: &str, tokens: &HashMap<String, String>) -> Option<Color> {
    let value = value.trim();
    let looks_like_color = ["#", "rgb(", "rgba(", "var(--pv-", "color-mix("].iter().any(|prefix| value.starts_with(prefix));
    looks_like_color.then(|| color(value, tokens)).flatten()
}

/// `#0b0c0f`, `rgb(21 23 28 / .94)`, `var(--pv-accent)` or
/// `color-mix(in srgb, var(--pv-accent) 16%, #15171c)` → channels 0-1.
pub(super) fn color(value: &str, tokens: &HashMap<String, String>) -> Option<Color> {
    let value = value.trim();
    if let Some(at) = value.find("color-mix(") {
        let rest = &value[at + "color-mix(".len()..];
        let inner = rest.strip_suffix(')').or_else(|| rest.split(')').next())?;
        let mut parts = split_top(inner).into_iter();
        let _space = parts.next()?;
        let first = parts.next()?.trim();
        let second = parts.next().unwrap_or("transparent").trim();
        let (a, share) = weighted(first, tokens)?;
        let b = color(second, tokens).unwrap_or((0.0, 0.0, 0.0, 0.0));
        return Some(mix(a, share, b));
    }
    if let Some(at) = value.find("var(--pv-") {
        let rest = &value[at + 4..];
        let end = rest.find(')')?;
        let name = rest[..end].trim();
        return tokens.get(name).and_then(|inner| color(inner, tokens));
    }
    if let Some(at) = value.find('#') {
        let hex = value[at + 1..].chars().take_while(char::is_ascii_hexdigit).collect::<String>();
        // `#fff` is `#ffffff`; six digits are the sheet's usual spelling.
        let hex = match hex.len() {
            3 => hex.chars().flat_map(|c| [c, c]).collect(),
            _ => hex,
        };
        if hex.len() == 6 {
            let rgb = u32::from_str_radix(&hex, 16).ok()?;
            return Some((((rgb >> 16) & 0xff) as f32 / 255.0, ((rgb >> 8) & 0xff) as f32 / 255.0, (rgb & 0xff) as f32 / 255.0, 1.0));
        }
    }
    let at = value.find("rgb(")?;
    let rest = &value[at + 4..];
    let end = rest.find(')')?;
    let inner = &rest[..end];
    let (channels, alpha) = match inner.split_once('/') {
        Some((channels, alpha)) => (channels, alpha.trim().parse::<f32>().ok()?),
        None => (inner, 1.0),
    };
    let mut parts = channels.split([' ', ',']).map(str::trim).filter(|part| !part.is_empty());
    let r: f32 = parts.next()?.parse().ok()?;
    let g: f32 = parts.next()?.parse().ok()?;
    let b: f32 = parts.next()?.parse().ok()?;
    Some((r / 255.0, g / 255.0, b / 255.0, alpha))
}

/// `var(--pv-accent) 16%` → the colour and its share.
fn weighted(part: &str, tokens: &HashMap<String, String>) -> Option<(Color, f32)> {
    let percent = part.split_whitespace().find_map(|word| word.strip_suffix('%')?.parse::<f32>().ok()).map_or(1.0, |percent| percent / 100.0);
    Some((color(part, tokens)?, percent))
}

/// `a` at `share`, `b` at the rest, premultiplied as CSS mixes in srgb.
fn mix(a: Color, share: f32, b: Color) -> Color {
    let (ar, ag, ab, aa) = a;
    let (br, bg, bb, ba) = b;
    let k = 1.0 - share;
    let alpha = share * aa + k * ba;
    if alpha <= 0.0 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    ((share * ar * aa + k * br * ba) / alpha, (share * ag * aa + k * bg * ba) / alpha, (share * ab * aa + k * bb * ba) / alpha, alpha)
}

/// `6px` → `6.0`, or a `var(--pv-*)` that holds one; a `clamp(...)` is not a
/// token length.
pub(super) fn length(value: &str, tokens: &HashMap<String, String>) -> Option<f32> {
    let value = value.trim();
    if value.starts_with("var(") {
        let end = value.find(')')?;
        let name = value[4..end].trim();
        return tokens.get(name).and_then(|inner| length(inner, tokens));
    }
    value.strip_suffix("px")?.trim().parse::<f32>().ok()
}

/// The first family of a font stack, unquoted. A stack is a comma list: a
/// bare word is not one (`none`, `right`, `dark`).
pub(super) fn family(value: &str) -> Option<String> {
    if !value.contains(',') {
        return None;
    }
    let first = value.split(',').next()?.trim();
    let name = first.trim_matches(|c| c == '\'' || c == '"');
    (!name.is_empty() && !name.contains('(') && !name.starts_with("clamp")).then(|| name.to_owned())
}

/// Every `px` length of a value, in order.
pub(super) fn lengths(value: &str) -> Vec<f32> {
    numbers_with(value, "px")
}

/// Every `vh` length of a value, as a fraction.
pub(super) fn vh(value: &str) -> Vec<f32> {
    numbers_with(value, "vh").into_iter().map(|number| number / 100.0).collect()
}

/// Every bare number of a value: `font: 600 14px/1.25` → `[600.0, 14.0, 1.25]`.
pub(super) fn numbers(value: &str) -> Vec<f32> {
    let mut found = Vec::new();
    let mut at = 0;
    let bytes = value.as_bytes();
    while at < bytes.len() {
        let start = at;
        while at < bytes.len() && (bytes[at].is_ascii_digit() || bytes[at] == b'.' || bytes[at] == b'-') {
            at += 1;
        }
        if at > start {
            let word = &value[start..at];
            if let Ok(number) = word.parse::<f32>() {
                found.push(number);
            }
        } else {
            at += 1;
        }
    }
    found
}

fn numbers_with(value: &str, unit: &str) -> Vec<f32> {
    let mut found = Vec::new();
    for (at, _) in value.match_indices(unit) {
        let before = &value[..at];
        let start = before.rfind(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).map_or(0, |index| index + 1);
        let word = before[start..].trim_start_matches('-');
        if let Ok(number) = word.parse::<f32>() {
            found.push(number);
        }
    }
    found
}

/// Splits on commas that are not inside parentheses.
fn split_top(value: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (at, c) in value.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&value[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&value[start..]);
    parts
}
