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
