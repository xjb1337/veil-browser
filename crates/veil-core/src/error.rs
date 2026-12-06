use thiserror::Error;

pub type Result<T> = std::result::Result<T, VeilError>;

#[derive(Debug, Error)]
pub enum VeilError {
    #[error("crypto error: {0}")]
    Crypto(String),

    #[error("validation error: {0}")]
    Validation(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("storage error: {0}")]
    Storage(String),

    #[error("proxy error: {0}")]
    Proxy(String),

    #[error("launcher error: {0}")]
    Launcher(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("internal error: {0}")]
    Internal(String),
}
