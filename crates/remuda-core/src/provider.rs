use crate::{CapabilitySet, SessionId, SessionPhase, SessionSpec};

/// A non-secret provider readiness check.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DoctorCheck {
    /// Check identifier for operator output.
    pub name: String,
    /// Whether the check passed.
    pub passed: bool,
    /// Safe diagnostic evidence.
    pub evidence: String,
}

/// Provider-originated events reserved for host draining and preemptible capacity.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProviderEvent {
    /// Capacity will disappear after the provided epoch deadline.
    Interrupting {
        session_id: SessionId,
        deadline_epoch_ms: u64,
    },
    /// A provider resource no longer exists.
    CapacityLost { session_id: SessionId },
    /// Provider health has degraded.
    HealthDegraded { evidence: String },
}

/// A checkpoint opaque to the core and valid only for its provider.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Checkpoint {
    /// Provider-specific checkpoint reference.
    pub reference: String,
}

/// Provider errors are mapped to typed failures at the daemon boundary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProviderError {
    /// A referenced resource is absent.
    NotFound,
    /// The provider does not implement this optional operation.
    Unsupported,
    /// Infrastructure is temporarily unavailable.
    Unavailable(String),
    /// The request cannot be executed as given.
    InvalidRequest(String),
}

/// The provider contract. Operations with an ID must be idempotent.
pub trait Provider: Send + Sync {
    /// Stable identifier, such as `tart` or `mock`.
    fn name(&self) -> &str;
    /// Capabilities actually provided by this host.
    fn capabilities(&self) -> CapabilitySet;
    /// Checks image, required tooling, and capacity evidence before a session is accepted.
    fn doctor(&self) -> Vec<DoctorCheck>;
    /// Creates one isolated resource for a record already persisted as `Provisioning`.
    ///
    /// # Errors
    ///
    /// Returns provider-specific creation failures.
    fn create(&self, id: &SessionId, spec: &SessionSpec) -> Result<CreatedSession, ProviderError>;
    /// Stops guest activity using provider-specific graceful-stop semantics.
    ///
    /// # Errors
    ///
    /// Returns provider-specific stop failures.
    fn stop(&self, id: &SessionId) -> Result<(), ProviderError>;
    /// Removes the backing resource. Repeating this call must be safe.
    ///
    /// # Errors
    ///
    /// Returns provider-specific deletion failures.
    fn destroy(&self, id: &SessionId) -> Result<(), ProviderError>;
    /// Lists provider reality for reconciliation after a daemon restart.
    ///
    /// # Errors
    ///
    /// Returns provider-specific inspection failures.
    fn list(&self) -> Result<Vec<ProviderSession>, ProviderError>;
    /// Returns queued provider events; v0.1 providers may return an empty vector.
    ///
    /// # Errors
    ///
    /// Returns provider-specific event polling failures.
    fn poll_events(&self) -> Result<Vec<ProviderEvent>, ProviderError>;
    /// Captures provider state when supported by its capabilities.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::Unsupported`] when unavailable or a provider-specific capture failure.
    fn checkpoint(&self, _id: &SessionId) -> Result<Checkpoint, ProviderError> {
        Err(ProviderError::Unsupported)
    }
    /// Restores a captured checkpoint when supported by its capabilities.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::Unsupported`] when unavailable or a provider-specific restore failure.
    fn restore(&self, _checkpoint: &Checkpoint) -> Result<CreatedSession, ProviderError> {
        Err(ProviderError::Unsupported)
    }
}

/// Provider-authoritative data returned after creation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreatedSession {
    /// Backing resource identity.
    pub resource_id: String,
    /// Authoritative guest working directory.
    pub guest_cwd: String,
}

/// Provider reality used for reconciliation, never as lifecycle source of truth.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProviderSession {
    /// Immutable Remuda session identity.
    pub id: SessionId,
    /// Provider-observed lifecycle phase.
    pub phase: SessionPhase,
}
