use crate::{
    AbsoluteGuestPath, AttachToken, AttachTokenHash, AttemptId, BootstrapMetadata, BootstrapSecret,
    CapabilitySet, DurableLaunch, GuestRelayPhase, SessionId, SessionPhase, SessionSpec,
};
use std::os::unix::net::UnixStream;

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
    /// Returns the immutable guest workspace that a declared v0.2 workload will receive.
    ///
    /// The daemon calls this before durable acceptance of a declared workload, so a restart never
    /// needs to infer workspace authority from provider-local memory or a later command result.
    /// Legacy requests without a declared workload do not call this method.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::Unsupported`] when the provider cannot make this immutable
    /// workspace contract before resource creation, or another provider-specific validation
    /// failure.
    fn declared_guest_workspace(
        &self,
        _spec: &SessionSpec,
    ) -> Result<AbsoluteGuestPath, ProviderError> {
        Err(ProviderError::Unsupported)
    }
    /// Creates one isolated resource for a record already persisted as `Provisioning`.
    ///
    /// `attach_token_hash` is a non-secret verifier that a provider may deliver only through the
    /// private guest bootstrap path; it is never the raw attachment bearer.
    ///
    /// # Errors
    ///
    /// Returns provider-specific creation failures.
    fn create(
        &self,
        id: &SessionId,
        spec: &SessionSpec,
        attach_token_hash: &AttachTokenHash,
    ) -> Result<CreatedSession, ProviderError>;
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
    /// Inspects one fixed guest relay without starting a workload or opening an attachment stream.
    ///
    /// The daemon compares this non-secret evidence to its immutable session, attempt, and relay
    /// facts during restart reconciliation. Providers without a stable guest relay endpoint return
    /// [`ProviderError::Unsupported`].
    ///
    /// # Errors
    ///
    /// Returns provider-specific inspection failures.
    fn inspect_relay(&self, _id: &SessionId) -> Result<RelayInspection, ProviderError> {
        Err(ProviderError::Unsupported)
    }
    /// Opens a workload stream after the provider has proved the exact immutable attempt it owns.
    ///
    /// The returned producer identity is checked by the daemon before any client bytes are
    /// bridged. Providers that do not expose a workload transport return `Unsupported`.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::Unsupported`] by default.
    fn attach(
        &self,
        _id: &SessionId,
        _attempt_id: &AttemptId,
        _launch: Option<&DurableLaunch>,
        _attach_token: &AttachToken,
    ) -> Result<ProviderAttachment, ProviderError> {
        Err(ProviderError::Unsupported)
    }
    /// Delivers one opaque bootstrap payload over a provider-private guest channel.
    ///
    /// Implementations must neither retain the payload nor place it in provider state, command
    /// arguments, ordinary environment variables, or diagnostic evidence.  The acknowledgement
    /// repeats only non-secret metadata and is checked by the daemon before it becomes durable.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::Unsupported`] when the provider has no private delivery channel.
    fn deliver_bootstrap(
        &self,
        _id: &SessionId,
        _secret: &BootstrapSecret,
    ) -> Result<BootstrapDelivery, ProviderError> {
        Err(ProviderError::Unsupported)
    }
    /// Removes one previously delivered bootstrap target during cleanup.
    ///
    /// The daemon supplies only non-secret metadata. Repeating the operation must be safe.
    ///
    /// # Errors
    ///
    /// Providers without a delivery channel use the default no-op so a failed bootstrap attempt
    /// can still converge through normal resource destruction.
    fn remove_bootstrap(
        &self,
        _id: &SessionId,
        _metadata: &BootstrapMetadata,
    ) -> Result<(), ProviderError> {
        Ok(())
    }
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

/// Provider acknowledgement for a private bootstrap write, excluding all payload bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BootstrapDelivery {
    /// External credential reference acknowledged by the provider.
    pub id: String,
    /// Exact guest-private target acknowledged by the provider.
    pub guest_path: AbsoluteGuestPath,
}

/// Provider-owned duplex stream and identity proof for one workload attachment.
pub struct ProviderAttachment {
    /// Immutable attempt identity asserted by the provider before the daemon bridges bytes.
    pub attempt_id: AttemptId,
    /// Local full-duplex workload transport.
    pub stream: UnixStream,
}

impl std::fmt::Debug for ProviderAttachment {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ProviderAttachment")
            .field("attempt_id", &self.attempt_id)
            .field("stream", &"[REDACTED LOCAL STREAM]")
            .finish()
    }
}

/// Provider-authoritative data returned after creation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreatedSession {
    /// Backing resource identity.
    pub resource_id: String,
    /// Authoritative guest working directory.
    pub guest_cwd: String,
    /// The provider delivered the private descriptor and received the exact relay acknowledgement.
    ///
    /// The daemon records durable `ready` only when this is true for a declared workload.
    pub relay_ready: bool,
}

/// Provider reality used for reconciliation, never as lifecycle source of truth.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProviderSession {
    /// Immutable Remuda session identity.
    pub id: SessionId,
    /// Provider-observed lifecycle phase.
    pub phase: SessionPhase,
}

/// Non-secret guest-relay evidence returned by a no-side-effect provider inspection.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelayInspection {
    /// Session identity claimed by the guest relay.
    pub session_id: SessionId,
    /// Immutable attempt identity claimed by the guest relay.
    pub attempt_id: AttemptId,
    /// Durable relay identity claimed by the guest relay.
    pub relay_identity: String,
    /// Current relay state, not a host lifecycle authority by itself.
    pub phase: GuestRelayPhase,
}
