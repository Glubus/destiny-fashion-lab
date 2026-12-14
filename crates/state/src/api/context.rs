/// Whether the request for the page carried a session cookie. Provided as
/// context by the server so the page can lay out the signed-in view before
/// it learns who is signed in; a hint only, the session may have ended.
#[derive(Debug, Clone, Copy)]
pub struct SessionHint(pub bool);

/// The site's origin (`https://host`, no trailing slash) for the absolute
/// URLs of `og:` tags and API examples. Provided as context by the server
/// from `settings.site.public_url`.
#[derive(Debug, Clone)]
pub struct PublicUrl(pub String);
