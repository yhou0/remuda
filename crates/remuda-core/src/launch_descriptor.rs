use crate::{
    AbsoluteGuestPath, AttachTokenHash, AttemptId, BootstrapSecret, SessionId, ValidationError,
    WorkloadSpec,
};
use std::fmt;

/// The only descriptor schema version accepted by the first guest relay.
pub const LAUNCH_DESCRIPTOR_VERSION_V1: u16 = 1;
/// The only relay protocol version accepted by the first guest relay.
pub const RELAY_PROTOCOL_VERSION_V1: u16 = 1;
/// Maximum private descriptor payload bytes, excluding its four-byte length prefix.
pub const MAX_LAUNCH_DESCRIPTOR_BYTES: usize = 64 * 1024;

/// Immutable relay parameters carried in a private launch descriptor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelayDescriptor {
    protocol_version: u16,
    maximum_frame_bytes: usize,
}

impl RelayDescriptor {
    /// Creates the supported v1 relay parameter set.
    ///
    /// # Errors
    ///
    /// Rejects a version or frame bound the v1 relay cannot interpret exactly.
    pub fn new(protocol_version: u16, maximum_frame_bytes: usize) -> Result<Self, ValidationError> {
        if protocol_version != RELAY_PROTOCOL_VERSION_V1
            || maximum_frame_bytes != MAX_LAUNCH_DESCRIPTOR_BYTES
        {
            return Err(ValidationError::InvalidRelayDescriptor);
        }
        Ok(Self {
            protocol_version,
            maximum_frame_bytes,
        })
    }

    /// Returns the supported v1 relay parameter set.
    #[must_use]
    pub fn v1() -> Self {
        Self {
            protocol_version: RELAY_PROTOCOL_VERSION_V1,
            maximum_frame_bytes: MAX_LAUNCH_DESCRIPTOR_BYTES,
        }
    }

    /// Returns the relay protocol version.
    #[must_use]
    pub const fn protocol_version(&self) -> u16 {
        self.protocol_version
    }

    /// Returns the private descriptor frame limit.
    #[must_use]
    pub const fn maximum_frame_bytes(&self) -> usize {
        self.maximum_frame_bytes
    }
}

/// Private immutable input consumed by the trusted guest relay before a workload starts.
///
/// This type intentionally has no public wire conversion. Its closed canonical encoding and
/// length-prefix transport belong to the provider-private LD-03 slice.
#[derive(Clone, Eq, PartialEq)]
pub struct LaunchDescriptor {
    descriptor_version: u16,
    session_id: SessionId,
    attempt_id: AttemptId,
    image_digest: String,
    created_at_epoch_ms: u64,
    expires_at_epoch_ms: u64,
    guest_workspace: AbsoluteGuestPath,
    relay_identity: String,
    workload: WorkloadSpec,
    attach_token_hash: AttachTokenHash,
    bootstrap: Option<BootstrapSecret>,
    relay: RelayDescriptor,
}

impl LaunchDescriptor {
    /// Creates a bounded, v1-private descriptor before any provider side effect.
    ///
    /// # Errors
    ///
    /// Rejects unsupported versions, mutable image references, invalid time windows, and relay
    /// parameters the v1 guest cannot interpret.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        descriptor_version: u16,
        session_id: SessionId,
        attempt_id: AttemptId,
        image_digest: String,
        created_at_epoch_ms: u64,
        expires_at_epoch_ms: u64,
        guest_workspace: AbsoluteGuestPath,
        relay_identity: String,
        workload: WorkloadSpec,
        attach_token_hash: AttachTokenHash,
        bootstrap: Option<BootstrapSecret>,
        relay: RelayDescriptor,
    ) -> Result<Self, ValidationError> {
        if descriptor_version != LAUNCH_DESCRIPTOR_VERSION_V1 {
            return Err(ValidationError::InvalidLaunchDescriptorVersion);
        }
        if !is_immutable_image(&image_digest) {
            return Err(ValidationError::InvalidLaunchDescriptorImage);
        }
        if created_at_epoch_ms == 0 || expires_at_epoch_ms <= created_at_epoch_ms {
            return Err(ValidationError::InvalidLaunchDescriptorExpiry);
        }
        if !crate::workload::valid_relay_identity(&relay_identity) {
            return Err(ValidationError::InvalidRelayIdentity);
        }
        if let Some(bootstrap) = &bootstrap {
            if bootstrap.is_expired_at(created_at_epoch_ms) {
                return Err(ValidationError::InvalidLaunchDescriptorExpiry);
            }
        }
        Ok(Self {
            descriptor_version,
            session_id,
            attempt_id,
            image_digest,
            created_at_epoch_ms,
            expires_at_epoch_ms,
            guest_workspace,
            relay_identity,
            workload,
            attach_token_hash,
            bootstrap,
            relay,
        })
    }

    /// Returns whether the descriptor must not start a workload at the supplied instant.
    #[must_use]
    pub const fn is_expired_at(&self, now_epoch_ms: u64) -> bool {
        self.expires_at_epoch_ms <= now_epoch_ms
    }

    /// Returns the closed descriptor schema version.
    #[must_use]
    pub const fn descriptor_version(&self) -> u16 {
        self.descriptor_version
    }

    /// Returns the exact immutable session identity.
    #[must_use]
    pub fn session_id(&self) -> &SessionId {
        &self.session_id
    }

    /// Returns the exact immutable attempt identity.
    #[must_use]
    pub fn attempt_id(&self) -> &AttemptId {
        &self.attempt_id
    }

    /// Returns the pinned image identity.
    #[must_use]
    pub fn image_digest(&self) -> &str {
        &self.image_digest
    }

    /// Returns the descriptor creation timestamp used for expiry validation.
    #[must_use]
    pub const fn created_at_epoch_ms(&self) -> u64 {
        self.created_at_epoch_ms
    }

    /// Returns the absolute descriptor expiry timestamp.
    #[must_use]
    pub const fn expires_at_epoch_ms(&self) -> u64 {
        self.expires_at_epoch_ms
    }

    /// Returns the guest-side mounted workspace identity.
    #[must_use]
    pub fn guest_workspace(&self) -> &AbsoluteGuestPath {
        &self.guest_workspace
    }

    /// Returns the immutable non-secret identity that the guest relay must report on inspection.
    #[must_use]
    pub fn relay_identity(&self) -> &str {
        &self.relay_identity
    }

    /// Returns the exact shell-free workload argument vector specification.
    #[must_use]
    pub fn workload(&self) -> &WorkloadSpec {
        &self.workload
    }

    /// Returns the non-secret verifier accepted by the relay for one private attachment proof.
    #[must_use]
    pub const fn attach_token_hash(&self) -> &AttachTokenHash {
        &self.attach_token_hash
    }

    /// Returns opaque bootstrap data only at the private delivery seam.
    #[must_use]
    pub fn bootstrap(&self) -> Option<&BootstrapSecret> {
        self.bootstrap.as_ref()
    }

    /// Returns the relay parameters the guest must enforce.
    #[must_use]
    pub fn relay(&self) -> &RelayDescriptor {
        &self.relay
    }
}

impl fmt::Debug for LaunchDescriptor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("LaunchDescriptor([REDACTED])")
    }
}

fn is_immutable_image(value: &str) -> bool {
    value.len() <= 2048
        && !value
            .bytes()
            .any(|byte| byte == 0 || byte.is_ascii_control())
        && value.contains("@sha256:")
        && !value.ends_with("@sha256:")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor(
        descriptor_version: u16,
        created_at_epoch_ms: u64,
        expires_at_epoch_ms: u64,
        relay: RelayDescriptor,
    ) -> Result<LaunchDescriptor, ValidationError> {
        LaunchDescriptor::new(
            descriptor_version,
            SessionId::parse("ses_descriptor_test")?,
            AttemptId::parse("att-descriptor-test")?,
            "ghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            created_at_epoch_ms,
            expires_at_epoch_ms,
            AbsoluteGuestPath::parse("/Users/admin/remuda")?,
            "relay-ses_descriptor_test".into(),
            WorkloadSpec::new(vec!["/usr/local/bin/remuda-fixture".into(), "--serve".into()])?,
            AttachTokenHash::from_bytes([1; 32]),
            Some(BootstrapSecret::new(
                "bootstrap-descriptor-test",
                expires_at_epoch_ms,
                AbsoluteGuestPath::parse("/private/remuda/bootstrap")?,
                b"seeded-launch-descriptor-bootstrap".to_vec(),
            )?),
            relay,
        )
    }

    #[test]
    fn v1_descriptor_retains_exact_non_secret_launch_facts() {
        let descriptor = descriptor(1, 10, 20, RelayDescriptor::v1()).expect("valid v1 descriptor");

        assert_eq!(descriptor.session_id().as_str(), "ses_descriptor_test");
        assert_eq!(descriptor.attempt_id().as_str(), "att-descriptor-test");
        assert_eq!(
            descriptor.descriptor_version(),
            LAUNCH_DESCRIPTOR_VERSION_V1
        );
        assert_eq!(descriptor.created_at_epoch_ms(), 10);
        assert_eq!(descriptor.expires_at_epoch_ms(), 20);
        assert_eq!(descriptor.guest_workspace().as_str(), "/Users/admin/remuda");
        assert_eq!(descriptor.relay_identity(), "relay-ses_descriptor_test");
        assert_eq!(descriptor.workload().argv()[1], "--serve");
        assert_eq!(descriptor.attach_token_hash().as_bytes(), &[1; 32]);
        assert_eq!(
            descriptor.relay().maximum_frame_bytes(),
            MAX_LAUNCH_DESCRIPTOR_BYTES
        );
        assert!(!descriptor.is_expired_at(19));
        assert!(descriptor.is_expired_at(20));
    }

    #[test]
    fn descriptor_rejects_unsupported_version_times_images_and_relay_limits() {
        assert!(descriptor(2, 10, 20, RelayDescriptor::v1()).is_err());
        assert!(descriptor(1, 0, 20, RelayDescriptor::v1()).is_err());
        assert!(descriptor(1, 20, 20, RelayDescriptor::v1()).is_err());
        assert!(RelayDescriptor::new(2, MAX_LAUNCH_DESCRIPTOR_BYTES).is_err());
        assert!(RelayDescriptor::new(RELAY_PROTOCOL_VERSION_V1, 1024).is_err());
        assert!(!is_immutable_image("ghcr.io/example/macos:latest"));
    }

    #[test]
    fn descriptor_debug_never_discloses_private_bootstrap_or_workload_data() {
        let descriptor = descriptor(1, 10, 20, RelayDescriptor::v1()).expect("valid descriptor");
        let diagnostics = format!("{descriptor:?}");

        assert!(!diagnostics.contains("seeded-launch-descriptor-bootstrap"));
        assert!(!diagnostics.contains("remuda-fixture"));
        assert_eq!(diagnostics, "LaunchDescriptor([REDACTED])");
    }
}
