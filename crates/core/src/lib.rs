//! Types shared by every Fadrcast crate.

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid configuration: {0}")]
    Config(String),
    #[error("engine error: {0}")]
    Engine(String),
    #[error("another operation is in progress")]
    Busy,
    #[error("storage error: {0}")]
    Storage(String),
}
