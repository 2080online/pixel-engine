//! One error type for the engine. Each message says what is wrong in plain words.

use std::fmt;

#[derive(Debug)]
pub enum Error {
    /// The data is not a file of the expected format, or it is damaged.
    Format(String),
    /// The file or the sprite is valid, but it uses something that this engine does not have yet.
    Unsupported(String),
    /// A value does not fit the format or the model.
    Invalid(String),
    Io(std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Format(text) => write!(f, "{text}"),
            Error::Unsupported(text) => write!(f, "not supported: {text}"),
            Error::Invalid(text) => write!(f, "{text}"),
            Error::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::Io(error)
    }
}
