use crate::{CapabilitySet, ValidationError};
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

/// An immutable request accepted by the host-local admission owner.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SessionSpec {
    /// Pinned OCI image reference. Mutable tags are rejected at the API boundary.
    pub image_digest: String,
    /// Capabilities that must be met exactly before a provider is touched.
    pub required_capabilities: CapabilitySet,
    /// Allows a future provider to move work after interruption.
    pub relocatable: bool,
}

impl SessionSpec {
    /// Validates safety properties before any irreversible side effect.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::MutableImageReference`] unless `image_digest` has a
    /// non-empty OCI SHA-256 digest component.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.image_digest.contains("@sha256:") && !self.image_digest.ends_with("@sha256:") {
            Ok(())
        } else {
            Err(ValidationError::MutableImageReference)
        }
    }
}

/// Lifecycle states, including preemption states reserved for future providers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionPhase {
    /// A durable attempt exists but provider creation is incomplete.
    Provisioning,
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
            Self::Provisioning | Self::Running | Self::Draining | Self::Relocating | Self::Stopping
        )
    }

    /// Validates explicitly allowed lifecycle edges.
    #[must_use]
    pub const fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (
                Self::Provisioning,
                Self::Running | Self::Stopping | Self::Failed
            ) | (
                Self::Running,
                Self::Draining | Self::Stopping | Self::Failed
            ) | (
                Self::Draining,
                Self::Relocating | Self::Evicted | Self::Stopping
            ) | (
                Self::Relocating,
                Self::Running | Self::Evicted | Self::Failed
            ) | (Self::Stopping, Self::Destroyed | Self::Failed)
        )
    }

    /// Returns the stable persistence and wire representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Provisioning => "provisioning",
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
            "provisioning" => Some(Self::Provisioning),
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
    /// Current state-machine phase.
    pub phase: SessionPhase,
    /// Provider-specific backing resource identity, once provisioned.
    pub provider_resource_id: Option<String>,
    /// Provider-authoritative working directory in the guest.
    pub guest_cwd: Option<String>,
    /// An opaque correlation key propagated in events and typed results.
    pub causation_id: String,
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
