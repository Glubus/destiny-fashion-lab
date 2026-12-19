/// Why the catalog could not be read, written or imported.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// No item has this hash.
    #[error("no item with hash {hash}")]
    NotFound { hash: u32 },
    #[error("the database failed")]
    Db(#[from] sea_orm::DbErr),
    /// The manifest lacks something the import needs.
    #[error("the manifest lists no {what}")]
    Manifest { what: &'static str },
    /// The Destiny 1 API answers only calls with the application's key.
    #[error("the Destiny 1 manifest needs the Bungie API key (BUNGIE_API_KEY)")]
    ApiKeyMissing,
    /// Bungie answered a platform call with an error.
    #[error("Bungie refused the call: {status}")]
    Refused { status: String },
    /// The HTTP client could not be built.
    #[error("building the HTTP client failed")]
    Client(#[source] reqwest::Error),
    /// A download from Bungie failed.
    #[error("downloading {url} failed")]
    Download {
        url: String,
        #[source]
        source: reqwest::Error,
    },
    /// Bungie sent JSON that is not what the import reads.
    #[error("unexpected JSON")]
    Json(#[from] serde_json::Error),
    /// The gear database does not unzip.
    #[error("the gear zip is not readable")]
    Zip(#[from] zip::result::ZipError),
    /// A temporary file of the import failed.
    #[error("a file of the import failed")]
    Io(#[from] std::io::Error),
}
