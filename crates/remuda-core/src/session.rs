use crate::{
    BootstrapMetadata, BootstrapSecret, CapabilitySet, DurableLaunch, ValidationError, WorkloadSpec,
    WorkspaceRoot,
};
use sha2::{Digest, Sha256};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// A unique, immutable identifier for one session attempt.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SessionId(String);

impl SessionId {
    /// Generates a locally unique ID without a UUID runtime dependency.
    #[must_use]
    pub fn new() -> Self {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        Self(format!("ses_{millis:032x}_{sequence:016x}"))
    }

    /// Parses an ID received from a store or wire transport.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::InvalidSessionId`] for malformed values.
    pub fn parse(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        if value.starts_with("ses_")
            && value.len() > 8
            && value
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '_')
        {
            Ok(Self(value))
        } else {
            Err(ValidationError::InvalidSessionId)
        }
    }

    /// Returns the string representation used at protocol boundaries.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for SessionId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// A caller-supplied immutable identifier for one logical work attempt.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct AttemptId(String);

impl AttemptId {
    /// Generates an opaque attempt ID for v0.1 compatibility callers.
    #[must_use]
    pub fn new() -> Self {
        let session_id = SessionId::new();
        Self(session_id.as_str().replacen("ses_", "att_", 1))
    }

    /// Parses a caller-supplied immutable attempt ID.
    ///
    /// # Errors
    ///
    /// Returns an error for empty, oversized, or unsafe identifiers.
    pub fn parse(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        if valid_identifier(&value, 128) {
            Ok(Self(value))
        } else {
            Err(ValidationError::InvalidAttemptId)
        }
    }

    /// Returns the protocol representation.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for AttemptId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for AttemptId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// An opaque, 256-bit credential authorizing one workload attachment.
///
/// The daemon creates this value from its operating system CSPRNG before it accepts a session.
/// It is intentionally not `Display` so diagnostic output cannot accidentally disclose it.
#[derive(Clone, Eq, PartialEq)]
pub struct AttachToken(String);

impl AttachToken {
    /// Creates a token from exactly 32 random bytes supplied by the daemon.
    #[must_use]
    pub fn from_random_bytes(bytes: [u8; 32]) -> Self {
        let mut value = String::with_capacity(64);
        for byte in bytes {
            use std::fmt::Write as _;
            let _ = write!(value, "{byte:02x}");
        }
        Self(value)
    }

    /// Parses the wire and persistence representation of a 256-bit token.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::InvalidAttachToken`] unless the value is exactly 64 lowercase
    /// hexadecimal characters.
    pub fn parse(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        if value.len() == 64
            && value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
        {
            Ok(Self(value))
        } else {
            Err(ValidationError::InvalidAttachToken)
        }
    }

    /// Returns the opaque representation for the authenticated wire response or private store.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns a non-secret verifier suitable for durable storage.
    #[must_use]
    pub fn verifier(&self) -> AttachTokenHash {
        let mut digest = Sha256::new();
        digest.update(self.0.as_bytes());
        AttachTokenHash(digest.finalize().into())
    }
}

impl fmt::Debug for AttachToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("AttachToken([REDACTED])")
    }
}

/// Non-secret SHA-256 verifier of an [`AttachToken`] persisted with a session record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AttachTokenHash([u8; 32]);

impl AttachTokenHash {
    /// Creates a verifier from one raw SHA-256 output after persistence decoding.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Returns the fixed-length raw SHA-256 output for private durable encoding.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Compares a presented credential's derived verifier without an early byte mismatch exit.
    #[must_use]
    pub fn matches(&self, candidate: &AttachToken) -> bool {
        let candidate = candidate.verifier();
        let mut mismatch = 0_u8;
        for (expected, received) in self.0.iter().zip(candidate.0.iter()) {
            mismatch |= expected ^ received;
        }
        mismatch == 0
    }
}

/// An immutable request accepted by the host-local admission owner.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SessionSpec {
    /// Caller-owned immutable work-attempt identity.
    pub attempt_id: AttemptId,
    /// Opaque key that maps exactly one immutable request to one durable record.
    pub idempotency_key: String,
    /// Pinned OCI image reference. Mutable tags are rejected at the API boundary.
    pub image_digest: String,
    /// Capabilities that must be met exactly before a provider is touched.
    pub required_capabilities: CapabilitySet,
    /// Optional host workspace root granted to this session.
    pub workspace_root: Option<WorkspaceRoot>,
    /// Allows a future provider to move work after interruption.
    pub relocatable: bool,
    /// Optional declared guest workload. The omitted form remains available to the v0.1
    /// compatibility path; a physical provider requires this field for the v0.2 guest contract.
    pub workload: Option<WorkloadSpec>,
    /// One opaque, non-persistent bootstrap payload for the private guest delivery seam.
    pub bootstrap: Option<BootstrapSecret>,
}

impl SessionSpec {
    /// Validates safety properties before any irreversible side effect.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::MutableImageReference`] unless `image_digest` has a
    /// non-empty OCI SHA-256 digest component.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if !self.image_digest.contains("@sha256:") || self.image_digest.ends_with("@sha256:") {
            return Err(ValidationError::MutableImageReference);
        }
        if !valid_idempotency_key(&self.idempotency_key) {
            return Err(ValidationError::InvalidIdempotencyKey);
        }
        if let Some(workload) = &self.workload {
            WorkloadSpec::new(workload.argv().to_vec())?;
        }
        Ok(())
    }

    /// Returns the durable, non-secret identity used to detect idempotency conflicts.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        format!(
            "attempt={}\nimage={}\ncapabilities={}\nworkspace_root={}\nrelocatable={}\nworkload={}\nbootstrap={}",
            self.attempt_id,
            self.image_digest,
            self.required_capabilities.canonical_description(),
            self.workspace_root
                .as_ref()
                .map_or_else(|| "-".to_owned(), ToString::to_string),
            self.relocatable,
            self.workload
                .as_ref()
                .map_or_else(|| "-".to_owned(), WorkloadSpec::canonical_description),
            self.bootstrap.as_ref().map_or_else(
                || "-".to_owned(),
                |bootstrap| {
                    let metadata = bootstrap.metadata();
                    format!(
                        "id={}\nexpiry={}\nguest_path={}",
                        metadata.id, metadata.expires_at_epoch_ms, metadata.guest_path
                    )
                }
            )
        )
    }
}

/// Lifecycle states, including preemption states reserved for future providers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionPhase {
    /// A validated request has durably reserved host capacity before provider work starts.
    Accepted,
    /// A durable attempt exists but provider creation is incomplete.
    Provisioning,
    /// The provider resource exists but has not yet proved guest readiness.
    Booting,
    /// The guest has provider-backed readiness evidence but no attach proof.
    GuestReady,
    /// The daemon is establishing the workload transport.
    Attaching,
    /// The transport producer acknowledged the exact attempt identity.
    Attached,
    /// The provider resource is ready for work.
    Running,
    /// The provider requested a graceful exit before capacity reclamation.
    Draining,
    /// The provider has reclaimed capacity.
    Evicted,
    /// The daemon is moving a checkpoint to another provider.
    Relocating,
    /// Stop has started and cleanup is retryable.
    Stopping,
    /// Cleanup completed and capacity was returned.
    Destroyed,
    /// A terminal provider or reconciliation failure occurred.
    Failed,
}

impl SessionPhase {
    /// Whether this state consumes a host capacity slot.
    #[must_use]
    pub const fn consumes_capacity(self) -> bool {
        matches!(
            self,
            Self::Accepted
                | Self::Provisioning
                | Self::Booting
                | Self::GuestReady
                | Self::Attaching
                | Self::Attached
                | Self::Running
                | Self::Draining
                | Self::Relocating
                | Self::Stopping
        )
    }

    /// Validates explicitly allowed lifecycle edges.
    #[must_use]
    pub const fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (
                Self::Accepted,
                Self::Provisioning | Self::Stopping | Self::Failed
            ) | (
                Self::Provisioning,
                Self::Booting | Self::Stopping | Self::Failed
            ) | (
                Self::Booting,
                Self::GuestReady | Self::Stopping | Self::Failed
            ) | (
                Self::GuestReady,
                Self::Attaching | Self::Stopping | Self::Failed
            ) | (
                Self::Attaching,
                Self::Attached | Self::Stopping | Self::Failed
            ) | (
                Self::Attached,
                Self::Running | Self::Stopping | Self::Failed
            ) | (
                Self::Running,
                Self::Attaching | Self::Draining | Self::Stopping | Self::Failed
            ) | (
                Self::Draining,
                Self::Relocating | Self::Evicted | Self::Stopping
            ) | (
                Self::Relocating,
                Self::Running | Self::Evicted | Self::Stopping | Self::Failed
            ) | (Self::Stopping, Self::Destroyed | Self::Failed)
        )
    }

    /// Returns the stable persistence and wire representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Provisioning => "provisioning",
            Self::Booting => "booting",
            Self::GuestReady => "guest-ready",
            Self::Attaching => "attaching",
            Self::Attached => "attached",
            Self::Running => "running",
            Self::Draining => "draining",
            Self::Evicted => "evicted",
            Self::Relocating => "relocating",
            Self::Stopping => "stopping",
            Self::Destroyed => "destroyed",
            Self::Failed => "failed",
        }
    }

    /// Parses a stable persistence and wire representation.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "accepted" => Some(Self::Accepted),
            "provisioning" => Some(Self::Provisioning),
            "booting" => Some(Self::Booting),
            "guest-ready" => Some(Self::GuestReady),
            "attaching" => Some(Self::Attaching),
            "attached" => Some(Self::Attached),
            "running" => Some(Self::Running),
            "draining" => Some(Self::Draining),
            "evicted" => Some(Self::Evicted),
            "relocating" => Some(Self::Relocating),
            "stopping" => Some(Self::Stopping),
            "destroyed" => Some(Self::Destroyed),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

/// Persisted session metadata. `guest_cwd` is provider-authoritative.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SessionRecord {
    /// Immutable attempt identity.
    pub id: SessionId,
    /// Caller-owned immutable work-attempt identity.
    pub attempt_id: AttemptId,
    /// Durable idempotency key that identifies this attempt's immutable request.
    pub idempotency_key: String,
    /// Non-secret fingerprint used to reject conflicting idempotency-key reuse.
    pub request_fingerprint: String,
    /// Current state-machine phase.
    pub phase: SessionPhase,
    /// Provider-specific backing resource identity, once provisioned.
    pub provider_resource_id: Option<String>,
    /// Provider-authoritative working directory in the guest.
    pub guest_cwd: Option<String>,
    /// Host workspace root granted to this session, if any.
    pub workspace_root: Option<WorkspaceRoot>,
    /// Non-secret verifier of the credential required by `AttachSession`.
    pub attach_token_hash: AttachTokenHash,
    /// Non-secret bootstrap metadata and delivery state; payload bytes are never durable.
    pub bootstrap: Option<BootstrapMetadata>,
    /// Non-secret immutable workload and relay facts once `sessions.v6` persists them.
    ///
    /// `None` is reserved for v1-v5 legacy records and must never be interpreted as a declared
    /// workload.
    pub durable_launch: Option<DurableLaunch>,
    /// An opaque correlation key propagated in events and typed results.
    pub causation_id: String,
}

fn valid_identifier(value: &str, maximum_bytes: usize) -> bool {
    !value.is_empty()
        && value.len() <= maximum_bytes
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn valid_idempotency_key(value: &str) -> bool {
    !value.is_empty() && value.len() <= 256 && !value.chars().any(char::is_control)
}

/// Structured failures that let the caller own retry policy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FailureClass {
    /// The request must be changed by the caller.
    AuthorActionable,
    /// Infrastructure may succeed after caller-controlled retry.
    TransientInfrastructure,
    /// No compatible provider can run this request.
    CapabilityUnsatisfiable,
    /// Suitable capacity is temporarily occupied.
    CapacityBusy,
}

/// A result shaped for agent and orchestration consumers rather than a raw exit code.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OperationResult<T> {
    /// Successful operation value, if any.
    pub value: Option<T>,
    /// Classified reason for failure, if any.
    pub failure: Option<FailureClass>,
    /// Correlates this operation with emitted events.
    pub causation_id: String,
    /// Human-readable evidence that is safe to surface to callers.
    pub evidence: String,
}

impl<T> OperationResult<T> {
    /// Produces a successful result.
    #[must_use]
    pub fn success(value: T, causation_id: impl Into<String>) -> Self {
        Self {
            value: Some(value),
            failure: None,
            causation_id: causation_id.into(),
            evidence: String::new(),
        }
    }

    /// Produces a classified failure without hiding its evidence.
    #[must_use]
    pub fn failure(
        class: FailureClass,
        causation_id: impl Into<String>,
        evidence: impl Into<String>,
    ) -> Self {
        Self {
            value: None,
            failure: Some(class),
            causation_id: causation_id.into(),
            evidence: evidence.into(),
        }
    }
}
