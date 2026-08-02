//! Stable contracts shared by Remuda clients, daemons, and providers.

#![forbid(unsafe_code)]

mod capability;
mod error;
mod provider;
mod session;
mod workspace;

pub use capability::{CapabilitySet, Durability, Isolation};
pub use error::ValidationError;
pub use provider::{
    Checkpoint, CreatedSession, DoctorCheck, Provider, ProviderError, ProviderEvent,
    ProviderSession,
};
pub use session::{
    AttemptId, FailureClass, OperationResult, SessionId, SessionPhase, SessionRecord, SessionSpec,
};
pub use workspace::{WorkspacePath, WorkspaceRoot};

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
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-core-test".into(),
            image_digest: "ghcr.io/acme/macos:latest".into(),
            required_capabilities: CapabilitySet::new(),
            workspace_root: None,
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
