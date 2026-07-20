use remuda_core::{
    CapabilitySet, CreatedSession, DoctorCheck, Durability, Isolation, Provider, ProviderError,
    ProviderEvent, ProviderSession, SessionId, SessionPhase, SessionSpec,
};
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Operator-supplied configuration for a host's Tart provider.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TartConfig {
    /// Absolute or PATH-resolved Tart executable.
    pub binary: PathBuf,
    /// Xcode capability baked into approved images on this host.
    pub xcode: String,
    /// Simulator runtime baked into approved images on this host.
    pub simulator: String,
    /// Guest working directory established by the approved image recipe.
    pub guest_cwd: String,
}

impl Default for TartConfig {
    fn default() -> Self {
        Self {
            binary: PathBuf::from("tart"),
            xcode: "16.4".into(),
            simulator: "ios-18".into(),
            guest_cwd: "/Users/admin/remuda".into(),
        }
    }
}

/// A conservative Tart adapter for ephemeral macOS VM ownership.
///
/// It only passes arguments directly to `Command`; image references are never interpolated into a
/// shell. The approved image recipe owns guest provisioning and the returned working directory.
pub struct TartProvider {
    config: TartConfig,
}

impl TartProvider {
    /// Creates a provider from explicit, operator-owned host configuration.
    #[must_use]
    pub const fn new(config: TartConfig) -> Self {
        Self { config }
    }

    fn vm_name(id: &SessionId) -> String {
        format!("remuda-{id}")
    }

    fn execute(&self, arguments: &[&str]) -> Result<String, ProviderError> {
        let output = Command::new(&self.config.binary)
            .args(arguments)
            .output()
            .map_err(|error| command_error(&error))?;
        if output.status.success() {
            String::from_utf8(output.stdout)
                .map_err(|_| ProviderError::Unavailable("tart returned non-UTF-8 output".into()))
        } else {
            Err(ProviderError::Unavailable(format!(
                "tart {} exited with {}",
                arguments.first().unwrap_or(&"command"),
                output.status
            )))
        }
    }

    fn exists(&self, id: &SessionId) -> Result<bool, ProviderError> {
        Ok(self.list()?.iter().any(|session| &session.id == id))
    }
}

impl Provider for TartProvider {
    fn name(&self) -> &'static str {
        "tart"
    }

    fn capabilities(&self) -> CapabilitySet {
        CapabilitySet::new()
            .with_fact("os", "darwin")
            .with_fact("xcode", self.config.xcode.clone())
            .with_fact("simulator", self.config.simulator.clone())
            .with_isolation(Isolation::Vm)
            .with_durability(Durability::Durable)
    }

    fn doctor(&self) -> Vec<DoctorCheck> {
        ["--version", "list"]
            .into_iter()
            .map(|argument| {
                let result = self.execute(&[argument]);
                DoctorCheck {
                    name: format!("tart {argument}"),
                    passed: result.is_ok(),
                    evidence: result.unwrap_or_else(|error| match error {
                        ProviderError::Unavailable(message) => message,
                        _ => "tart command unavailable".into(),
                    }),
                }
            })
            .collect()
    }

    fn create(&self, id: &SessionId, spec: &SessionSpec) -> Result<CreatedSession, ProviderError> {
        let name = Self::vm_name(id);
        self.execute(&["clone", &spec.image_digest, &name])?;
        let spawned = Command::new(&self.config.binary)
            .args(["run", "--no-graphics", &name])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Err(error) = spawned {
            let _ = self.execute(&["delete", &name]);
            return Err(command_error(&error));
        }
        Ok(CreatedSession {
            resource_id: name,
            guest_cwd: self.config.guest_cwd.clone(),
        })
    }

    fn stop(&self, id: &SessionId) -> Result<(), ProviderError> {
        let name = Self::vm_name(id);
        if !self.exists(id)? {
            return Err(ProviderError::NotFound);
        }
        self.execute(&["stop", &name]).map(|_| ())
    }

    fn destroy(&self, id: &SessionId) -> Result<(), ProviderError> {
        let name = Self::vm_name(id);
        if !self.exists(id)? {
            return Ok(());
        }
        self.execute(&["delete", &name]).map(|_| ())
    }

    fn list(&self) -> Result<Vec<ProviderSession>, ProviderError> {
        Ok(self
            .execute(&["list"])?
            .lines()
            .filter_map(|line| line.split_whitespace().next())
            .filter_map(|name| name.strip_prefix("remuda-"))
            .filter_map(|id| SessionId::parse(id.to_owned()).ok())
            .map(|id| ProviderSession {
                id,
                phase: SessionPhase::Running,
            })
            .collect())
    }

    fn poll_events(&self) -> Result<Vec<ProviderEvent>, ProviderError> {
        Ok(vec![])
    }
}

fn command_error(error: &std::io::Error) -> ProviderError {
    ProviderError::Unavailable(format!("cannot execute tart: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_names_are_scoped_and_reversible() {
        let id = SessionId::new();
        let name = TartProvider::vm_name(&id);
        assert_eq!(name.strip_prefix("remuda-"), Some(id.as_str()));
    }
}
