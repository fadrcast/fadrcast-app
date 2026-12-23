pub mod engine;
pub mod now;

use fadrcast_core::Error;

/// Errors of the domain as HTTP answers: `{"message": "..."}`, the format of the whole API.
pub fn api_error(error: Error) -> laravel::Error {
    let status = match &error {
        Error::Busy => 409,
        Error::Config(_) => 422,
        Error::Engine(_) => 503,
        Error::Storage(_) => return error.into(),
    };
    let message = match error {
        Error::Engine(message) | Error::Config(message) => message,
        other => other.to_string(),
    };
    laravel::abort_with(status, message)
}
