//! Stable, dependency-free contracts shared by Remuda clients, daemons, and providers.
//!
//! The types in this crate deliberately model the v0.1 boundary. They do not contain a
//! scheduler or a transport implementation: each `remudad` owns host-local admission.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// A unique, immutable identifier for one session attempt.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SessionId(String);

impl SessionId {
    /// Generates a locally unique ID without adding a UUID runtime dependency.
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

    /// Parses an ID received from a trusted store or wire transport.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::InvalidSessionId`] when the string does not use the
    /// Remuda session ID form.
    pub fn parse(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        if value.starts_with("ses_")
            && value.len() > 8
            && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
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

/// The isolation guarantee requested by a client and reported by a provider.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Isolation {
    Vm,
    Container,
}

/// How resilient the backing capacity must be to interruption.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Durability {
    Durable,
    Preemptible,
}

/// Declarative requirements used for fail-closed admission.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CapabilitySet {
    facts: BTreeMap<String, String>,
    isolation: Option<Isolation>,
    durability: Option<Durability>,
}

impl CapabilitySet {
    /// Creates an empty set. Empty requirements match any provider.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an exact, typed-as-string capability fact such as `os=darwin`.
    #[must_use]
    pub fn with_fact(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.facts.insert(key.into(), value.into());
        self
    }

    /// Requires a specific isolation boundary.
    #[must_use]
    pub fn with_isolation(mut self, isolation: Isolation) -> Self {
        self.isolation = Some(isolation);
        self
    }

    /// Requires a specific durability class.
    #[must_use]
    pub fn with_durability(mut self, durability: Durability) -> Self {
        self.durability = Some(durability);
        self
    }

    /// Tests exact compatibility. Missing facts never silently match.
    #[must_use]
    pub fn satisfies(&self, required: &Self) -> bool {
        required
            .facts
            .iter()
            .all(|(key, value)| self.facts.get(key) == Some(value))
            && (required.isolation.is_none() || self.isolation == required.isolation)
            && (required.durability.is_none() || self.durability == required.durability)
    }
}

/// An immutable request accepted by the single host-local admission owner.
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
    /// Validates safety properties that must be true before any irreversible side effect.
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
    Provisioning,
    Running,
    Draining,
    Evicted,
    Relocating,
    Stopping,
    Destroyed,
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

    /// Whether no lifecycle actor, including the janitor, may mutate this session further.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Destroyed | Self::Failed | Self::Evicted)
    }

    /// Validates the explicitly allowed lifecycle edges.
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
}

/// Persisted session metadata. `guest_cwd` is provider-authoritative, never recalculated by clients.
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
    AuthorActionable,
    TransientInfrastructure,
    CapabilityUnsatisfiable,
    CapacityBusy,
}

/// A result shaped for agent and orchestration consumers rather than raw exit codes alone.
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

/// A non-secret provider readiness check.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DoctorCheck {
    pub name: String,
    pub passed: bool,
    pub evidence: String,
}

/// Provider-originated events reserved for host draining and preemptible capacity.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProviderEvent {
    Interrupting {
        session_id: SessionId,
        deadline_epoch_ms: u64,
    },
    CapacityLost {
        session_id: SessionId,
    },
    HealthDegraded {
        evidence: String,
    },
}

/// A checkpoint opaque to the core and valid only for its provider.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Checkpoint {
    pub reference: String,
}

/// Provider errors are intentionally explicit; callers map them to `FailureClass` at the boundary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProviderError {
    NotFound,
    Unsupported,
    Unavailable(String),
    InvalidRequest(String),
}

/// The provider contract. All operations must be idempotent where an ID is supplied.
pub trait Provider: Send + Sync {
    /// Stable identifier, e.g. `tart` or `mock`.
    fn name(&self) -> &str;
    /// Capabilities actually provided by this host.
    fn capabilities(&self) -> CapabilitySet;
    /// Checks image, required tooling, and capacity evidence before a session is accepted.
    fn doctor(&self) -> Vec<DoctorCheck>;
    /// Creates one isolated resource for a record already persisted as `Provisioning`.
    ///
    /// # Errors
    ///
    /// Returns a provider-specific error when creation cannot complete.
    fn create(&self, id: &SessionId, spec: &SessionSpec) -> Result<CreatedSession, ProviderError>;
    /// Stops guest activity using provider-specific graceful-stop semantics.
    ///
    /// # Errors
    ///
    /// Returns a provider-specific error when the stop request cannot be applied.
    fn stop(&self, id: &SessionId) -> Result<(), ProviderError>;
    /// Removes the backing resource. Repeating this call must be safe.
    ///
    /// # Errors
    ///
    /// Returns a provider-specific error when deletion cannot complete.
    fn destroy(&self, id: &SessionId) -> Result<(), ProviderError>;
    /// Lists provider reality for reconciliation after a daemon restart.
    ///
    /// # Errors
    ///
    /// Returns a provider-specific error when reality cannot be inspected.
    fn list(&self) -> Result<Vec<ProviderSession>, ProviderError>;
    /// Returns queued provider events; v0.1 Tart implementations may return an empty vector.
    ///
    /// # Errors
    ///
    /// Returns a provider-specific error when events cannot be read.
    fn poll_events(&self) -> Result<Vec<ProviderEvent>, ProviderError>;
    /// Captures provider state when supported by its capabilities.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::Unsupported`] when checkpointing is unavailable, or a
    /// provider-specific error when capture fails.
    fn checkpoint(&self, _id: &SessionId) -> Result<Checkpoint, ProviderError> {
        Err(ProviderError::Unsupported)
    }
    /// Restores a captured checkpoint when supported by its capabilities.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::Unsupported`] when restoration is unavailable, or a
    /// provider-specific error when restoration fails.
    fn restore(&self, _checkpoint: &Checkpoint) -> Result<CreatedSession, ProviderError> {
        Err(ProviderError::Unsupported)
    }
}

/// Provider-authoritative data returned after creation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreatedSession {
    pub resource_id: String,
    pub guest_cwd: String,
}

/// A provider reality record used only for reconciliation, not as lifecycle source of truth.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProviderSession {
    pub id: SessionId,
    pub phase: SessionPhase,
}

/// Domain validation errors returned before any provider side effect.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValidationError {
    MutableImageReference,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capabilities_fail_closed_when_a_fact_is_missing() {
        let available = CapabilitySet::new().with_fact("os", "darwin");
        let needed = CapabilitySet::new()
            .with_fact("os", "darwin")
            .with_fact("xcode", "16");
        assert!(!available.satisfies(&needed));
    }

    #[test]
    fn mutable_tags_are_rejected_before_dispatch() {
        let spec = SessionSpec {
            image_digest: "ghcr.io/acme/macos:latest".into(),
            required_capabilities: CapabilitySet::new(),
            relocatable: false,
        };
        assert_eq!(spec.validate(), Err(ValidationError::MutableImageReference));
    }

    #[test]
    fn terminal_sessions_have_no_outgoing_edges() {
        assert!(!SessionPhase::Destroyed.can_transition_to(SessionPhase::Running));
        assert!(SessionPhase::Stopping.can_transition_to(SessionPhase::Destroyed));
    }
}
