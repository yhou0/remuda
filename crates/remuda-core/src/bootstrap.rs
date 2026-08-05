use crate::ValidationError;
use std::fmt;

/// Largest opaque bootstrap payload accepted by the public protocol.
pub const MAX_BOOTSTRAP_SECRET_BYTES: usize = 32 * 1024;

/// A normalized absolute path in the guest namespace.
///
/// It deliberately rejects traversal and repeated separators so prefix checks remain
/// component-safe without consulting a host filesystem.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AbsoluteGuestPath(String);

impl AbsoluteGuestPath {
    /// Parses one non-root, bounded, normalized guest path.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::InvalidBootstrapGuestPath`] for non-absolute, unsafe, or
    /// oversized paths.
    pub fn parse(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        let safe_component = |component: &str| {
            !component.is_empty()
                && component != "."
                && component != ".."
                && !component
                    .bytes()
                    .any(|byte| byte == 0 || byte.is_ascii_control())
        };
        if value.len() < 2
            || value.len() > 1024
            || !value.starts_with('/')
            || !value[1..].split('/').all(safe_component)
        {
            return Err(ValidationError::InvalidBootstrapGuestPath);
        }
        Ok(Self(value))
    }

    /// Returns the normalized protocol representation.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns true when this path is the supplied root or one of its descendants.
    #[must_use]
    pub fn is_at_or_below(&self, root: &Self) -> bool {
        self.0 == root.0
            || self
                .0
                .strip_prefix(root.as_str())
                .is_some_and(|suffix| suffix.starts_with('/'))
    }
}

impl fmt::Display for AbsoluteGuestPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Opaque bootstrap bytes. Formatting intentionally never reveals their contents or size.
#[derive(Clone, Eq, PartialEq)]
pub struct SecretBytes(Vec<u8>);

impl SecretBytes {
    /// Validates and stores one bounded, non-empty opaque payload.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::InvalidBootstrapPayload`] when the payload is empty or too
    /// large.
    pub fn new(bytes: Vec<u8>) -> Result<Self, ValidationError> {
        if bytes.is_empty() || bytes.len() > MAX_BOOTSTRAP_SECRET_BYTES {
            return Err(ValidationError::InvalidBootstrapPayload);
        }
        Ok(Self(bytes))
    }

    /// Returns the bytes only at the private provider-delivery seam.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for SecretBytes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SecretBytes([REDACTED])")
    }
}

/// Non-secret, durable state of one bootstrap delivery.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BootstrapDeliveryStatus {
    /// The payload remains only in daemon memory and has not reached the provider channel.
    Pending,
    /// The provider acknowledged private delivery to its guest-side target.
    Delivered,
    /// The provider acknowledged removal during session cleanup.
    Removed,
}

impl BootstrapDeliveryStatus {
    /// Returns the stable durable and wire representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Delivered => "delivered",
            Self::Removed => "removed",
        }
    }

    /// Parses a previously persisted delivery status.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pending" => Some(Self::Pending),
            "delivered" => Some(Self::Delivered),
            "removed" => Some(Self::Removed),
            _ => None,
        }
    }
}

/// Non-secret metadata allowed in durable session state and diagnostics.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BootstrapMetadata {
    /// Caller-provided opaque reference for external credential authority.
    pub id: String,
    /// Absolute expiry interpreted by the daemon's local wall clock.
    pub expires_at_epoch_ms: u64,
    /// Guest-private target selected by the caller.
    pub guest_path: AbsoluteGuestPath,
    /// Redacted lifecycle evidence for private delivery and cleanup.
    pub delivery_status: BootstrapDeliveryStatus,
}

impl BootstrapMetadata {
    /// Reconstructs durable non-secret bootstrap metadata.
    ///
    /// # Errors
    ///
    /// Returns a validation error for malformed identifiers, expiry, or guest paths.
    pub fn new(
        id: impl Into<String>,
        expires_at_epoch_ms: u64,
        guest_path: AbsoluteGuestPath,
        delivery_status: BootstrapDeliveryStatus,
    ) -> Result<Self, ValidationError> {
        let id = id.into();
        if !valid_bootstrap_id(&id) {
            return Err(ValidationError::InvalidBootstrapId);
        }
        if expires_at_epoch_ms == 0 {
            return Err(ValidationError::InvalidBootstrapExpiry);
        }
        Ok(Self {
            id,
            expires_at_epoch_ms,
            guest_path,
            delivery_status,
        })
    }

    /// Returns whether the payload is expired at the supplied daemon-clock instant.
    #[must_use]
    pub const fn is_expired_at(&self, now_epoch_ms: u64) -> bool {
        self.expires_at_epoch_ms <= now_epoch_ms
    }
}

/// One caller-provided opaque bootstrap payload.
///
/// Its bytes are intentionally excluded from derived `Debug` output and durable metadata.
#[derive(Clone, Eq, PartialEq)]
pub struct BootstrapSecret {
    metadata: BootstrapMetadata,
    bytes: SecretBytes,
}

impl BootstrapSecret {
    /// Creates a bounded bootstrap payload from transport-decoded bytes.
    ///
    /// # Errors
    ///
    /// Returns validation errors without including any payload bytes in their evidence.
    pub fn new(
        id: impl Into<String>,
        expires_at_epoch_ms: u64,
        guest_path: AbsoluteGuestPath,
        bytes: Vec<u8>,
    ) -> Result<Self, ValidationError> {
        Ok(Self {
            metadata: BootstrapMetadata::new(
                id,
                expires_at_epoch_ms,
                guest_path,
                BootstrapDeliveryStatus::Pending,
            )?,
            bytes: SecretBytes::new(bytes)?,
        })
    }

    /// Returns metadata without exposing the payload.
    #[must_use]
    pub fn metadata(&self) -> BootstrapMetadata {
        self.metadata.clone()
    }

    /// Returns the opaque payload only to a provider's private delivery method.
    #[must_use]
    pub fn bytes(&self) -> &SecretBytes {
        &self.bytes
    }

    /// Returns whether the payload has expired at the supplied daemon-clock instant.
    #[must_use]
    pub const fn is_expired_at(&self, now_epoch_ms: u64) -> bool {
        self.metadata.is_expired_at(now_epoch_ms)
    }
}

impl fmt::Debug for BootstrapSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BootstrapSecret")
            .field("id", &self.metadata.id)
            .field("expires_at_epoch_ms", &self.metadata.expires_at_epoch_ms)
            .field("guest_path", &self.metadata.guest_path)
            .field("bytes", &"[REDACTED]")
            .finish()
    }
}

fn valid_bootstrap_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bootstrap_bytes_redact_and_enforce_the_public_bound() {
        let marker = b"seeded-bootstrap-marker".to_vec();
        let secret = BootstrapSecret::new(
            "bootstrap-test",
            1,
            AbsoluteGuestPath::parse("/private/remuda/bootstrap").expect("safe target"),
            marker.clone(),
        )
        .expect("valid bootstrap secret");

        assert!(!format!("{secret:?}").contains("seeded-bootstrap-marker"));
        assert_eq!(secret.bytes().as_bytes(), marker);
        assert!(SecretBytes::new(vec![0; MAX_BOOTSTRAP_SECRET_BYTES + 1]).is_err());
        assert!(SecretBytes::new(Vec::new()).is_err());
    }

    #[test]
    fn guest_targets_are_normalized_and_component_safe() {
        let root = AbsoluteGuestPath::parse("/workspace").expect("safe root");
        let child = AbsoluteGuestPath::parse("/workspace/private/bootstrap").expect("safe child");
        assert!(child.is_at_or_below(&root));
        assert!(AbsoluteGuestPath::parse("/workspace/../private/bootstrap").is_err());
        assert!(AbsoluteGuestPath::parse("/workspace//bootstrap").is_err());
    }
}
