//! The words the app uses for a call that failed: the only place that turns
//! a [`FnError`] into text for the visitor.

use dfl_types::error::ErrorCode;
use server_fns::FnError;

/// The call that failed; the same refusal reads differently on each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// A catalog search.
    Catalog,
    /// One item's display data.
    Item,
    /// Saving the outfit being edited.
    Save,
    /// Deleting one of the visitor's outfits.
    Delete,
    /// Saving or unsaving another's outfit.
    SetSaved,
    /// Wearing an outfit on a character.
    Wear,
    /// The page of outfits the visitor saved.
    ReadSaved,
    /// The page of outfits the visitor made.
    ReadOutfits,
    /// What Bungie says of a character or its loadouts.
    ReadBungie,
    /// A loadout read from a DIM link.
    ImportDim,
    /// What people say about an outfit: its likes, comments and tags.
    ReadSocial,
    /// Liking an outfit, or taking the like back.
    Like,
    /// Writing a comment under an outfit.
    Comment,
    /// Deleting a comment.
    DeleteComment,
    /// Changing the tags of an outfit.
    SetTags,
}

const SESSION_ENDED: &str = "Your Bungie session has ended: sign in again.";
const NO_ANSWER: &str = "The server did not answer, try again.";
const OUTFIT_GONE: &str = "This outfit does not exist any more.";
const CHARACTER_GONE: &str = "This character was not found.";
const BUNGIE_DOWN: &str = "Bungie did not answer, try again in a moment.";
const APPLY_RUNNING: &str =
    "An outfit is already being applied for this account: wait for it to finish";
const SIGN_IN_OFF: &str = "Sign-in with Bungie is not configured on this server";
/// The end of a wear whose stream broke: what it changed is unknown.
pub const WEAR_CUT: &str = "The answer was cut short: look in game for what changed.";

/// What a refusal means to the visitor, whatever the call.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cause {
    SignedOut,
    Missing,
    Forbidden,
    BadRequest,
    BungieDown,
    DimDown,
    Busy,
    SignInOff,
    Limited,
    Other,
}

impl Cause {
    /// No wildcard: a new code does not compile until its meaning is chosen.
    const fn of(code: ErrorCode) -> Self {
        match code {
            ErrorCode::Unauthorized => Self::SignedOut,
            ErrorCode::NotFound => Self::Missing,
            ErrorCode::Forbidden => Self::Forbidden,
            ErrorCode::BadRequest => Self::BadRequest,
            ErrorCode::BungieUnavailable => Self::BungieDown,
            ErrorCode::DimUnavailable => Self::DimDown,
            ErrorCode::ApplyInProgress => Self::Busy,
            ErrorCode::SignInUnavailable => Self::SignInOff,
            ErrorCode::RateLimited => Self::Limited,
            ErrorCode::OwnedUnavailable
            | ErrorCode::OutfitLimit
            | ErrorCode::InvalidOutfit
            | ErrorCode::CrossOriginRequest
            | ErrorCode::BundleTooLarge
            | ErrorCode::CdnUnavailable
            | ErrorCode::CdnCacheFull
            | ErrorCode::Conflict
            | ErrorCode::InternalServerError
            | ErrorCode::Unknown => Self::Other,
        }
    }
}

/// The fields a refused save names, with why, in the server's order.
#[must_use]
pub fn field_errors(error: &FnError) -> Vec<(String, String)> {
    match error {
        FnError::Api { body, .. } => body
            .errors
            .iter()
            .flatten()
            .map(|(field, message)| (field.clone(), message.clone()))
            .collect(),
        _ => Vec::new(),
    }
}

/// The text for `error`, which `action` met.
#[must_use]
pub fn explain(error: &FnError, action: Action) -> String {
    use {Action::*, Cause::*};
    let (status, body) = match error {
        FnError::Api { status, body, .. } => (*status, body),
        FnError::Network(message) => {
            return match action {
                Delete | SetSaved | Wear | ReadSocial | Like | Comment | DeleteComment
                | SetTags => NO_ANSWER.to_owned(),
                _ => message.clone(),
            };
        }
        FnError::Decode(message) => return message.clone(),
        FnError::Cut => {
            return match action {
                Wear => WEAR_CUT.to_owned(),
                _ => "The answer was cut short, try again.".to_owned(),
            };
        }
    };
    let text = match (action, Cause::of(body.error)) {
        (Save, SignedOut) => "Sign in with Bungie to save outfits.",
        (Save, Limited) => "Too many saves, try again in a few moments.",
        // Another refusal says why itself: a field, the limit of outfits.
        (Save, _) => {
            return body
                .description
                .clone()
                .unwrap_or_else(|| format!("error {status}"));
        }
        // The server says what is wrong with the link.
        (ImportDim, BadRequest) => {
            return body
                .description
                .clone()
                .unwrap_or_else(|| "This is not a DIM loadout link.".to_owned());
        }
        (ImportDim, Missing) => "DIM has no loadout at this link.",
        (_, DimDown) => "DIM did not answer, try again in a moment.",
        (_, Busy) => APPLY_RUNNING,
        (_, SignInOff) => SIGN_IN_OFF,
        (Delete, SignedOut)
        | (SetSaved, SignedOut)
        | (ReadBungie, SignedOut)
        | (Wear, SignedOut) => SESSION_ENDED,
        (Delete, Forbidden) => "Only the author can delete this outfit.",
        (Delete, Missing) | (SetSaved, Missing) => OUTFIT_GONE,
        (ReadBungie, Missing) | (Wear, Missing) => CHARACTER_GONE,
        (ReadBungie, BungieDown) | (Wear, BungieDown) => BUNGIE_DOWN,
        (Wear, BadRequest) => "This outfit is for another class than this character.",
        (ReadSaved, SignedOut) => "Sign in to see your saved outfits.",
        (ReadOutfits, SignedOut) => "Sign in to see your outfits.",
        (ReadSocial, Missing) | (Like, Missing) | (Comment, Missing) | (SetTags, Missing) => {
            OUTFIT_GONE
        }
        (Like, SignedOut) | (DeleteComment, SignedOut) | (SetTags, SignedOut) => SESSION_ENDED,
        (Comment, SignedOut) => "Sign in with Bungie to comment.",
        (Comment, Limited) => "You are commenting too fast: try again in a moment.",
        // The server says which word or which tag it refused.
        (Comment, BadRequest) => {
            return body
                .description
                .clone()
                .unwrap_or_else(|| "The comment was refused.".to_owned());
        }
        (SetTags, BadRequest) => {
            return body
                .description
                .clone()
                .unwrap_or_else(|| "The tags were refused.".to_owned());
        }
        (DeleteComment, Forbidden) => "Only the comment's author can delete it.",
        (SetTags, Forbidden) => "Only the creator can change this outfit's tags.",
        (Catalog, _) => return format!("Loading the catalog failed (error {status})."),
        (Item, _) => return format!("Loading the item failed (error {status})."),
        (Delete, _) => return format!("Deleting the outfit failed (error {status})."),
        (SetSaved, _) => return format!("Saving the outfit failed (error {status})."),
        (Wear, _) => return format!("Wearing the outfit failed (error {status})."),
        (ReadSaved, _) => return format!("Reading your saved outfits failed (error {status})."),
        (ReadOutfits, _) => return format!("Reading your outfits failed (error {status})."),
        (ReadBungie, _) => return format!("Reading it from Bungie failed (error {status})."),
        (ImportDim, _) => return format!("Reading the DIM loadout failed (error {status})."),
        (ReadSocial, _) => {
            return format!(
                "Reading the outfit's likes, comments and tags failed (error {status})."
            );
        }
        (Like, _) => return format!("Liking the outfit failed (error {status})."),
        (Comment, _) => return format!("Writing the comment failed (error {status})."),
        (DeleteComment, _) => return format!("Deleting the comment failed (error {status})."),
        (SetTags, _) => return format!("Saving the tags failed (error {status})."),
    };
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dfl_types::error::ErrorBody;

    fn api(code: ErrorCode) -> FnError {
        FnError::from_body(code.status(), ErrorBody::new(code, "Server's words"))
    }

    fn status(status: u16, code: ErrorCode) -> FnError {
        FnError::from_body(status, ErrorBody::new(code, ""))
    }

    /// What the server writes for a refusal (the strings of its own tests)
    /// reads as the error of a function, and says something.
    #[test]
    fn the_bodies_the_server_writes_are_errors_the_app_reads() {
        for (status, body) in [
            (
                404,
                r#"{"error":"not_found","description":"Resource was not found"}"#,
            ),
            (
                422,
                r#"{"error":"invalid_outfit","description":"The outfit is not valid","errors":{"name":"name is empty"}}"#,
            ),
            (409, r#"{"error":"owned_unavailable","description":"d"}"#),
            (400, r#"{"error":"Bad Request"}"#),
            (502, r#"{"error":"bungie_unavailable","description":"d"}"#),
        ] {
            let body: ErrorBody = serde_json::from_str(body).expect("a body");
            let error = FnError::from_body(status, body);
            let wire = serde_json::to_string(&error).expect("writes");
            let read: FnError = serde_json::from_str(&wire).expect("reads");
            assert_eq!(read, error);
            assert_eq!(read.status(), Some(status));
            assert!(!explain(&read, Action::Save).is_empty());
        }
    }

    /// Every message the hand-written client had, word for word, by the
    /// refusal it was written for.
    #[test]
    fn the_messages_of_the_hand_written_client_stay() {
        use Action::*;
        use ErrorCode::*;
        let cases = [
            (Delete, status(401, Unauthorized), SESSION_ENDED),
            (
                Delete,
                status(403, Forbidden),
                "Only the author can delete this outfit.",
            ),
            (
                Delete,
                status(404, NotFound),
                "This outfit does not exist any more.",
            ),
            (
                Delete,
                status(500, InternalServerError),
                "Deleting the outfit failed (error 500).",
            ),
            (
                Delete,
                FnError::Network("x".into()),
                "The server did not answer, try again.",
            ),
            (SetSaved, status(401, Unauthorized), SESSION_ENDED),
            (
                SetSaved,
                status(404, NotFound),
                "This outfit does not exist any more.",
            ),
            (
                SetSaved,
                status(500, InternalServerError),
                "Saving the outfit failed (error 500).",
            ),
            (
                SetSaved,
                FnError::Network("x".into()),
                "The server did not answer, try again.",
            ),
            (
                ReadSaved,
                status(401, Unauthorized),
                "Sign in to see your saved outfits.",
            ),
            (
                ReadSaved,
                status(500, InternalServerError),
                "Reading your saved outfits failed (error 500).",
            ),
            (
                ReadOutfits,
                status(401, Unauthorized),
                "Sign in to see your outfits.",
            ),
            (
                ReadOutfits,
                status(500, InternalServerError),
                "Reading your outfits failed (error 500).",
            ),
            (ReadBungie, status(401, Unauthorized), SESSION_ENDED),
            (
                ReadBungie,
                status(404, NotFound),
                "This character was not found.",
            ),
            (
                ReadBungie,
                status(502, BungieUnavailable),
                "Bungie did not answer, try again in a moment.",
            ),
            (
                ReadBungie,
                status(500, InternalServerError),
                "Reading it from Bungie failed (error 500).",
            ),
            (
                Wear,
                status(400, BadRequest),
                "This outfit is for another class than this character.",
            ),
            (Wear, status(401, Unauthorized), SESSION_ENDED),
            (Wear, status(404, NotFound), "This character was not found."),
            (
                Wear,
                status(502, BungieUnavailable),
                "Bungie did not answer, try again in a moment.",
            ),
            (
                Wear,
                status(500, InternalServerError),
                "Wearing the outfit failed (error 500).",
            ),
            (
                Wear,
                FnError::Network("x".into()),
                "The server did not answer, try again.",
            ),
            (
                Wear,
                FnError::Cut,
                "The answer was cut short: look in game for what changed.",
            ),
            (
                Save,
                status(401, Unauthorized),
                "Sign in with Bungie to save outfits.",
            ),
            (
                Save,
                status(429, RateLimited),
                "Too many saves, try again in a few moments.",
            ),
            (Save, FnError::Network("offline".into()), "offline"),
            (Save, FnError::Decode("bad body".into()), "bad body"),
            (Catalog, FnError::Network("offline".into()), "offline"),
        ];
        for (action, error, expected) in cases {
            assert_eq!(explain(&error, action), expected, "{action:?} {error:?}");
        }
    }

    /// A refusal that is not about a field says why itself.
    #[test]
    fn a_refused_save_speaks_with_the_servers_words() {
        assert_eq!(
            explain(&api(ErrorCode::OutfitLimit), Action::Save),
            "Server's words"
        );
        assert_eq!(
            explain(&status(500, ErrorCode::InternalServerError), Action::Save),
            "error 500"
        );
    }

    /// Changes of C6 that the new codes make possible.
    #[test]
    fn busy_and_sign_in_off_have_their_own_words() {
        for action in [Action::Wear, Action::ReadBungie, Action::ReadSaved] {
            assert_eq!(
                explain(&api(ErrorCode::ApplyInProgress), action),
                "An outfit is already being applied for this account: wait for it to finish"
            );
            assert_eq!(
                explain(&api(ErrorCode::SignInUnavailable), action),
                "Sign-in with Bungie is not configured on this server"
            );
        }
    }

    #[test]
    fn a_status_without_words_is_named_by_its_number() {
        for action in [
            Action::Catalog,
            Action::Item,
            Action::Delete,
            Action::SetSaved,
            Action::Wear,
            Action::ReadSaved,
            Action::ReadOutfits,
            Action::ReadBungie,
        ] {
            assert!(
                explain(&status(418, ErrorCode::Unknown), action).contains("(error 418)"),
                "{action:?}"
            );
        }
    }
}
