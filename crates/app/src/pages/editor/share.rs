//! Links that post an outfit to social sites, for browsers without the Web
//! Share API.

use crate::core::api::encode_component;

/// A destination of the share menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareLink {
    pub label: &'static str,
    pub href: String,
}

/// Where to post `url` with `text` (the outfit's title): X, Reddit and
/// Bluesky, percent-encoded into the query string.
#[must_use]
pub fn links(url: &str, text: &str) -> [ShareLink; 3] {
    let url_param = encode_component(url);
    let text_param = encode_component(text);
    // Bluesky takes one text, which carries the link.
    let bluesky = encode_component(&format!("{text} {url}"));
    [
        ShareLink {
            label: "X",
            href: format!("https://twitter.com/intent/tweet?url={url_param}&text={text_param}"),
        },
        ShareLink {
            label: "Reddit",
            href: format!("https://www.reddit.com/submit?url={url_param}&title={text_param}"),
        },
        ShareLink {
            label: "Bluesky",
            href: format!("https://bsky.app/intent/compose?text={bluesky}"),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_the_link_and_the_text_for_each_site() {
        let [x, reddit, bluesky] = links("https://dfl.test/o/aB3?x=1&y=2", "Frost & Fire — Titan");
        assert_eq!(
            x.href,
            "https://twitter.com/intent/tweet?url=https%3A%2F%2Fdfl.test%2Fo%2FaB3%3Fx%3D1%26y%3D2\
             &text=Frost%20%26%20Fire%20%E2%80%94%20Titan"
        );
        assert_eq!(
            reddit.href,
            "https://www.reddit.com/submit?url=https%3A%2F%2Fdfl.test%2Fo%2FaB3%3Fx%3D1%26y%3D2\
             &title=Frost%20%26%20Fire%20%E2%80%94%20Titan"
        );
        assert_eq!(
            bluesky.href,
            "https://bsky.app/intent/compose?text=Frost%20%26%20Fire%20%E2%80%94%20Titan%20\
             https%3A%2F%2Fdfl.test%2Fo%2FaB3%3Fx%3D1%26y%3D2"
        );
    }
}
