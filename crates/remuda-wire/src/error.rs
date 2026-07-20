use std::fmt;

/// A malformed local wire message.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WireError {
    /// A request violated framing or field rules.
    Malformed(&'static str),
}

impl fmt::Display for WireError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(message) => {
                write!(formatter, "malformed remuda wire message: {message}")
            }
        }
    }
}

impl std::error::Error for WireError {}
