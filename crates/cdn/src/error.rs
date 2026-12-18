use std::sync::Arc;

use loco_rs::storage::StorageError;

/// Why a file could not be produced.
///
/// The requests waiting on one download all get its outcome, so the public
/// functions answer with an `Arc<Error>`: the single-flight table hands the
/// one error to every waiter instead of cloning it.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Bungie has no such file (now or, from its negative cache, lately).
    #[error("Bungie's CDN has no such file")]
    NotFound,
    /// Bungie did not answer or failed.
    #[error("Bungie's CDN did not answer")]
    Unavailable(#[source] Arc<reqwest::Error>),
    /// Bungie sent a file past the size cap.
    #[error("Bungie's CDN sent a file past the size cap")]
    TooLarge,
    /// The downloads were closed before this one could start.
    #[error("the downloads are closed")]
    Closed,
    /// The cache folder is at its quota.
    #[error("the CDN cache is full")]
    Full,
    /// A texture container that does not parse or write.
    #[error("the texture container is not valid")]
    Container(#[from] tgx::Error),
    /// An image that does not decode.
    #[error("the image does not decode")]
    Decode(#[from] image::ImageError),
    /// An image that is neither PNG nor JPEG.
    #[error("neither PNG nor JPEG")]
    UnknownImageKind,
    /// The WebP encoder refused the image.
    #[error("WebP encoding failed: {0}")]
    WebP(String),
    /// A re-encoding that failed, with the file it was for.
    #[error("{file} could not be re-encoded")]
    Reencode {
        file: String,
        #[source]
        source: Box<Error>,
    },
    /// A blocking task of the cache that did not finish.
    #[error("a task of the CDN cache failed")]
    Task(#[from] tokio::task::JoinError),
    /// The storage the files are kept in failed.
    #[error("the CDN storage failed")]
    Storage(#[from] StorageError),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reencoding_names_its_file_and_keeps_the_cause() {
        use std::error::Error as _;

        let err = Error::Reencode {
            file: "texture.png".to_owned(),
            source: Box::new(Error::UnknownImageKind),
        };
        assert_eq!(err.to_string(), "texture.png could not be re-encoded");
        assert_eq!(
            err.source().map(ToString::to_string).as_deref(),
            Some("neither PNG nor JPEG")
        );
    }
}
