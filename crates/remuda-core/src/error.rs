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
    /// The attach credential is not exactly 256 bits of lowercase hexadecimal text.
    InvalidAttachToken,
    /// A bootstrap reference identifier was malformed.
    InvalidBootstrapId,
    /// A bootstrap payload had no usable expiry timestamp.
    InvalidBootstrapExpiry,
    /// A bootstrap target was not a normalized, private absolute guest path.
    InvalidBootstrapGuestPath,
    /// A bootstrap payload was empty or exceeded its fixed input limit.
    InvalidBootstrapPayload,
    /// A declared workload command was empty, oversized, or contained unsafe control bytes.
    InvalidWorkload,
    /// The private launch descriptor version is unsupported.
    InvalidLaunchDescriptorVersion,
    /// The private launch descriptor image was mutable, empty, or unsafe.
    InvalidLaunchDescriptorImage,
    /// The private launch descriptor timestamp window was unusable or already expired.
    InvalidLaunchDescriptorExpiry,
    /// The guest relay protocol version or descriptor frame bound was unsupported.
    InvalidRelayDescriptor,
    /// A durable relay identity was empty, oversized, or unsafe for persistence.
    InvalidRelayIdentity,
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
            Self::InvalidAttachToken => formatter.write_str("invalid attach credential"),
            Self::InvalidBootstrapId => formatter.write_str("invalid bootstrap identifier"),
            Self::InvalidBootstrapExpiry => formatter.write_str("invalid bootstrap expiry"),
            Self::InvalidBootstrapGuestPath => formatter.write_str("invalid bootstrap guest path"),
            Self::InvalidBootstrapPayload => formatter.write_str("invalid bootstrap payload"),
            Self::InvalidWorkload => formatter.write_str("invalid workload command"),
            Self::InvalidLaunchDescriptorVersion => {
                formatter.write_str("unsupported private launch descriptor version")
            }
            Self::InvalidLaunchDescriptorImage => {
                formatter.write_str("invalid private launch descriptor image")
            }
            Self::InvalidLaunchDescriptorExpiry => {
                formatter.write_str("invalid private launch descriptor expiry")
            }
            Self::InvalidRelayDescriptor => formatter.write_str("invalid guest relay descriptor"),
            Self::InvalidRelayIdentity => formatter.write_str("invalid durable relay identity"),
            Self::InvalidIdempotencyKey => formatter.write_str("invalid idempotency key"),
            Self::InvalidWorkspacePath => formatter.write_str("invalid relative workspace path"),
            Self::InvalidWorkspaceRoot => formatter.write_str("invalid absolute workspace root"),
        }
    }
}

impl std::error::Error for ValidationError {}
