use crate::{AbsoluteGuestPath, ValidationError};
use std::fmt;

/// Maximum number of arguments in one declared guest workload.
pub const MAX_WORKLOAD_ARGUMENTS: usize = 128;
/// Maximum UTF-8 bytes in one declared workload argument.
pub const MAX_WORKLOAD_ARGUMENT_BYTES: usize = 4096;
/// Maximum combined UTF-8 bytes in a declared workload command line.
pub const MAX_WORKLOAD_TOTAL_BYTES: usize = 32 * 1024;
/// Maximum bytes in a non-secret relay identity persisted with a session.
pub const MAX_RELAY_IDENTITY_BYTES: usize = 128;

/// One immutable, shell-free workload command launched inside the guest.
///
/// The command is passed as an argument vector to the provider. Remuda never invokes a shell,
/// expands variables, or accepts a public environment map. A workload that participates in the
/// v0.2 guest contract must write the exact `REMUDA_READY v1 <session_id> <attempt_id>` line
/// before sending application bytes on its attach stream.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkloadSpec {
    argv: Vec<String>,
}

impl WorkloadSpec {
    /// Creates and validates one immutable workload argument vector.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::InvalidWorkload`] when the vector is empty, oversized, or
    /// contains a NUL/control character.
    pub fn new(argv: Vec<String>) -> Result<Self, ValidationError> {
        let total_bytes = argv.iter().try_fold(0_usize, |total, argument| {
            let bytes = argument.len();
            if argument.is_empty()
                || bytes > MAX_WORKLOAD_ARGUMENT_BYTES
                || argument
                    .bytes()
                    .any(|byte| byte == 0 || byte.is_ascii_control())
            {
                return None;
            }
            total.checked_add(bytes + 1)
        });
        if argv.is_empty()
            || argv.len() > MAX_WORKLOAD_ARGUMENTS
            || total_bytes.is_none_or(|bytes| bytes > MAX_WORKLOAD_TOTAL_BYTES)
        {
            return Err(ValidationError::InvalidWorkload);
        }
        Ok(Self { argv })
    }

    /// Returns the exact provider argument vector.
    #[must_use]
    pub fn argv(&self) -> &[String] {
        &self.argv
    }

    /// Returns a stable, non-secret fingerprint representation.
    #[must_use]
    pub fn canonical_description(&self) -> String {
        self.argv.join("\u{1f}")
    }
}

impl fmt::Display for WorkloadSpec {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_list().entries(&self.argv).finish()
    }
}

/// Immutable workload facts that may be persisted without secret delivery material.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DurableWorkload {
    /// A legacy v1-v5 record with no declared workload; recovery must retain `/bin/cat` semantics.
    LegacyCat,
    /// An exact declared v1 argument vector that must never be reconstructed from a fingerprint.
    DeclaredV1(WorkloadSpec),
}

/// Durable relay progress used for restart decisions, never as liveness authority by itself.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DurableLaunchStatus {
    /// No private relay bootstrap has started.
    NotStarted,
    /// Bootstrap may have reached the provider and requires inspection before retry.
    Starting,
    /// The relay acknowledged exact session/attempt identity.
    Ready,
    /// The relay/workload is terminal; a replacement requires a new attempt.
    Terminal,
}

impl DurableLaunchStatus {
    /// Returns the stable v6 store representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotStarted => "not-started",
            Self::Starting => "starting",
            Self::Ready => "ready",
            Self::Terminal => "terminal",
        }
    }
}

/// Non-secret immutable launch facts required to reconcile a declared workload after restart.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DurableLaunch {
    /// Explicit workload kind and exact argv when it was declared.
    pub workload: DurableWorkload,
    /// Private descriptor schema version used at admission.
    pub descriptor_version: u16,
    /// Guest relay protocol version used at admission.
    pub relay_protocol_version: u16,
    /// Bounded non-secret identity used to fence relay inspection.
    pub relay_identity: String,
    /// Provider-authoritative guest workspace mount identity.
    pub guest_workspace: AbsoluteGuestPath,
    /// Last durable relay progress checkpoint.
    pub status: DurableLaunchStatus,
}

impl DurableLaunch {
    /// Creates validated non-secret immutable launch facts before durable admission.
    ///
    /// # Errors
    ///
    /// Rejects zero protocol versions or unsafe relay identities.
    pub fn new(
        workload: DurableWorkload,
        descriptor_version: u16,
        relay_protocol_version: u16,
        relay_identity: String,
        guest_workspace: AbsoluteGuestPath,
        status: DurableLaunchStatus,
    ) -> Result<Self, ValidationError> {
        if descriptor_version == 0
            || relay_protocol_version == 0
            || !valid_relay_identity(&relay_identity)
        {
            return Err(ValidationError::InvalidRelayIdentity);
        }
        Ok(Self {
            workload,
            descriptor_version,
            relay_protocol_version,
            relay_identity,
            guest_workspace,
            status,
        })
    }
}

pub(crate) fn valid_relay_identity(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_RELAY_IDENTITY_BYTES
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workload_preserves_argument_boundaries_without_shell_parsing() {
        let workload = WorkloadSpec::new(vec![
            "/usr/local/bin/remuda-fixture".into(),
            "--label=hello world".into(),
        ])
        .expect("valid workload");
        assert_eq!(workload.argv()[1], "--label=hello world");
    }

    #[test]
    fn workload_rejects_empty_control_and_oversized_arguments() {
        assert!(WorkloadSpec::new(Vec::new()).is_err());
        assert!(WorkloadSpec::new(vec![String::new()]).is_err());
        assert!(WorkloadSpec::new(vec!["bad\narg".into()]).is_err());
        assert!(WorkloadSpec::new(vec!["x".repeat(MAX_WORKLOAD_ARGUMENT_BYTES + 1)]).is_err());
    }

    #[test]
    fn durable_launch_never_infers_declared_argv_and_bounds_relay_identity() {
        let launch = DurableLaunch::new(
            DurableWorkload::DeclaredV1(WorkloadSpec::new(vec!["/bin/cat".into()]).expect("argv")),
            1,
            1,
            "relay-identity-1".into(),
            AbsoluteGuestPath::parse("/Users/admin/remuda").expect("workspace"),
            DurableLaunchStatus::Starting,
        )
        .expect("valid durable launch");
        assert!(matches!(launch.workload, DurableWorkload::DeclaredV1(_)));
        assert_eq!(launch.status.as_str(), "starting");
        assert!(
            DurableLaunch::new(
                DurableWorkload::LegacyCat,
                0,
                1,
                "relay".into(),
                AbsoluteGuestPath::parse("/Users/admin/remuda").expect("workspace"),
                DurableLaunchStatus::NotStarted,
            )
            .is_err()
        );
        assert!(
            DurableLaunch::new(
                DurableWorkload::LegacyCat,
                1,
                1,
                "bad relay".into(),
                AbsoluteGuestPath::parse("/Users/admin/remuda").expect("workspace"),
                DurableLaunchStatus::NotStarted,
            )
            .is_err()
        );
    }
}
