use crate::ValidationError;
use std::fmt;

/// Maximum number of arguments in one declared guest workload.
pub const MAX_WORKLOAD_ARGUMENTS: usize = 128;
/// Maximum UTF-8 bytes in one declared workload argument.
pub const MAX_WORKLOAD_ARGUMENT_BYTES: usize = 4096;
/// Maximum combined UTF-8 bytes in a declared workload command line.
pub const MAX_WORKLOAD_TOTAL_BYTES: usize = 32 * 1024;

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
}
