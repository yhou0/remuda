use std::fmt;

/// Domain validation errors returned before any provider side effect.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValidationError {
    /// An OCI image reference did not carry an immutable digest.
    MutableImageReference,
    /// A session identifier was malformed.
    InvalidSessionId,
}

impl fmt::Display for ValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MutableImageReference => {
                formatter.write_str("image reference must contain a non-empty @sha256: digest")
            }
            Self::InvalidSessionId => formatter.write_str("invalid session identifier"),
        }
    }
}

impl std::error::Error for ValidationError {}
