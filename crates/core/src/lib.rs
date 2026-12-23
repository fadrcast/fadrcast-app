// SPDX-License-Identifier: AGPL-3.0-only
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
    #[error("{0} stations are already on air: this server is set to carry no more")]
    Full(usize),
    #[error("storage error: {0}")]
    Storage(String),
}
