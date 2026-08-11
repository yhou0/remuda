//! Stable contracts shared by Remuda clients, daemons, and providers.

#![forbid(unsafe_code)]

mod bootstrap;
mod capability;
mod error;
mod launch_descriptor;
mod provider;
mod relay;
mod session;
mod workload;
mod workspace;

pub use bootstrap::{
    AbsoluteGuestPath, BootstrapDeliveryStatus, BootstrapMetadata, BootstrapSecret,
    MAX_BOOTSTRAP_SECRET_BYTES, SecretBytes,
};
pub use capability::{CapabilitySet, Durability, Isolation};
pub use error::ValidationError;
pub use launch_descriptor::{
    LAUNCH_DESCRIPTOR_VERSION_V1, LaunchDescriptor, MAX_LAUNCH_DESCRIPTOR_BYTES,
    RELAY_PROTOCOL_VERSION_V1, RelayDescriptor,
};
pub use provider::{
    BootstrapDelivery, Checkpoint, CreatedSession, DoctorCheck, Provider, ProviderAttachment,
    ProviderError, ProviderEvent, ProviderSession, RelayInspection,
};
pub use relay::GuestRelayPhase;
pub use session::{
    AttachToken, AttachTokenHash, AttemptId, FailureClass, OperationResult, SessionId,
    SessionPhase, SessionRecord, SessionSpec,
};
pub use workload::{
    DurableLaunch, DurableLaunchStatus, DurableWorkload, MAX_RELAY_IDENTITY_BYTES,
    MAX_WORKLOAD_ARGUMENT_BYTES, MAX_WORKLOAD_ARGUMENTS, MAX_WORKLOAD_TOTAL_BYTES, WorkloadSpec,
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
            workload: None,
            bootstrap: None,
        };
        assert_eq!(spec.validate(), Err(ValidationError::MutableImageReference));
    }

    #[test]
    fn terminal_sessions_have_no_outgoing_edges() {
        assert!(!SessionPhase::Destroyed.can_transition_to(SessionPhase::Running));
        assert!(SessionPhase::Stopping.can_transition_to(SessionPhase::Destroyed));
    }

    #[test]
    fn relocation_can_be_cancelled_by_the_same_stop_compensation_path() {
        assert!(SessionPhase::Relocating.can_transition_to(SessionPhase::Stopping));
    }

    #[test]
    fn attach_tokens_require_exact_lowercase_hex_and_redact_debug_output() {
        let token = AttachToken::from_random_bytes([0xab; 32]);

        assert!(AttachToken::parse(token.as_str()).is_ok());
        assert!(AttachToken::parse("A".repeat(64)).is_err());
        assert!(!format!("{token:?}").contains(token.as_str()));
        assert!(token.verifier().matches(&token));
    }
}
