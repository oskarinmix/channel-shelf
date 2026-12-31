pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("network error: {0}")]
    Network(String),
    #[error("the server answered with status {0}")]
    Http(u16),
    #[error("not found")]
    NotFound,
    #[error("the daily YouTube API quota is used up")]
    Quota,
    #[error("the YouTube API key was rejected")]
    InvalidKey,
    #[error("unexpected response: {0}")]
    Format(String),
    #[error("not a YouTube channel, handle or video: {0}")]
    BadInput(String),
    #[error("a name is required")]
    EmptyName,
    #[error("that name is already in use")]
    Duplicate,
    #[error("this file is not a Channel Shelf export")]
    NotAnExport,
    #[error("this file was made by a newer version of Channel Shelf")]
    NewerExport,
    #[error("database error: {0}")]
    Database(rusqlite::Error),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(rusqlite::ErrorCode::ConstraintViolation) => Self::Duplicate,
            _ => Self::Database(error),
        }
    }
}
