//! The error type shared by every reader of the crate.

/// Why a container, its geometry, a skeleton or an animation could not be read.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The bytes do not start with `TGXM`.
    #[error("not a TGXM container (magic {0:?})")]
    Magic([u8; 4]),
    /// A read would run past the end of its buffer.
    #[error("{what} at byte {offset} runs past the end of a {len}-byte buffer")]
    Truncated {
        /// What was being read.
        what: &'static str,
        /// Where the read started.
        offset: usize,
        /// Length of the buffer read from.
        len: usize,
    },
    /// A container file name is not UTF-8.
    #[error("file name is not UTF-8")]
    Name,
    /// A name, a size or an offset does not fit its field in a container
    /// being written.
    #[error("{0} does not fit a TGXM container")]
    Unwritable(&'static str),
    /// The metadata names a file the container does not hold.
    #[error("container has no file named {0:?}")]
    MissingFile(String),
    /// Invalid JSON: render metadata, skeleton or animation file.
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// A vertex attribute type the decoder does not know.
    #[error("unknown vertex attribute type {0:?}")]
    AttributeType(String),
    /// A render mesh has no layout for one of its vertex streams.
    #[error("render mesh has no vertex stream layout")]
    NoLayout,
    /// The skeleton file is inconsistent.
    #[error("invalid skeleton: {0}")]
    Skeleton(&'static str),
    /// The animation file does not fit the skeleton or is incomplete.
    #[error("invalid animation: {0}")]
    Animation(&'static str),
    /// A dye animation table is malformed or holds a program the VM cannot
    /// run.
    #[error("invalid dye animation: {0}")]
    DyeAnimation(&'static str),
    /// A coop table (cross-item geometry rules) is malformed.
    #[error("invalid coop table: {0}")]
    Coop(&'static str),
    /// An effect table (the game's materials of gear parts) is malformed.
    #[error("invalid effect table: {0}")]
    Effect(&'static str),
}
