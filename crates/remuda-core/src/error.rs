use std::fmt;

/// Domain validation errors returned before any provider side effect.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValidationError {
    /// An OCI image reference did not carry an immutable digest.
    MutableImageReference,
    /// A session identifier was malformed.
    InvalidSessionId,
    /// An immutable caller attempt identifier was malformed.
    InvalidAttemptId,
    /// An idempotency key was empty, too long, or unsafe for durable storage.
    InvalidIdempotencyKey,
    /// A host-workspace relative path was empty, absolute, or contained an unsafe component.
    InvalidWorkspacePath,
    /// A host-workspace root was empty, relative, oversized, or contained a NUL byte.
    InvalidWorkspaceRoot,
}

impl fmt::Display for ValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MutableImageReference => {
                formatter.write_str("image reference must contain a non-empty @sha256: digest")
            }
            Self::InvalidSessionId => formatter.write_str("invalid session identifier"),
            Self::InvalidAttemptId => formatter.write_str("invalid immutable attempt identifier"),
            Self::InvalidIdempotencyKey => formatter.write_str("invalid idempotency key"),
            Self::InvalidWorkspacePath => formatter.write_str("invalid relative workspace path"),
            Self::InvalidWorkspaceRoot => formatter.write_str("invalid absolute workspace root"),
        }
    }
}

impl std::error::Error for ValidationError {}
