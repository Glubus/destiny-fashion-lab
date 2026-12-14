/// Percent-encodes a query string value.
pub(crate) fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Full URL of a Bungie icon path.
#[must_use]
pub fn icon_url(icon: &str) -> String {
    // The server serves the icons folder as WebP; other paths (Bungie's
    // placeholder images) stay on bungie.net.
    if icon.starts_with("/common/destiny2_content/icons/") {
        format!("/cdn{icon}")
    } else {
        format!("https://www.bungie.net{icon}")
    }
}
