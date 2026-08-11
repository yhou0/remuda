use crate::{
    relay_attach::{RelayAttachRequest, deliver_and_read_ack},
    relay_bootstrap::deliver_descriptor_to,
};
use remuda_core::{
    CapabilitySet, CreatedSession, DoctorCheck, Durability, GuestRelayPhase, Isolation, Provider,
    ProviderError, ProviderEvent, ProviderSession, RelayDescriptor, RelayInspection, SessionId,
    SessionPhase, SessionSpec,
};
use rustix::process::{Pid, Signal, kill_process_group};
use std::collections::BTreeMap;
use std::io::{self, Read};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DEFAULT_COMMAND_TIMEOUT: Duration = Duration::from_secs(60);
const DEFAULT_OUTPUT_LIMIT_BYTES: usize = 16 * 1024;
// Give a newly spawned Tart process enough time to report a short-lived launch failure under
// normal host scheduling pressure while keeping StartSession bounded.
const LAUNCH_OBSERVATION_WINDOW: Duration = Duration::from_millis(250);
const MIN_COMMAND_TIMEOUT: Duration = Duration::from_millis(100);
const MAX_COMMAND_TIMEOUT: Duration = Duration::from_secs(300);
const MIN_OUTPUT_LIMIT_BYTES: usize = 1024;
const MAX_OUTPUT_LIMIT_BYTES: usize = 1024 * 1024;
const RELAY_BOOTSTRAP_PATH: &str = "/usr/local/libexec/remuda-relay";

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
    /// Maximum duration for a finite Tart control command.
    pub command_timeout: Duration,
    /// Maximum captured bytes from either standard output or standard error.
    pub output_limit_bytes: usize,
}

impl Default for TartConfig {
    fn default() -> Self {
        Self {
            binary: PathBuf::from("tart"),
            xcode: "16.4".into(),
            simulator: "ios-18".into(),
            guest_cwd: "/Users/admin/remuda".into(),
            command_timeout: DEFAULT_COMMAND_TIMEOUT,
            output_limit_bytes: DEFAULT_OUTPUT_LIMIT_BYTES,
        }
    }
}

/// A conservative Tart adapter for ephemeral macOS VM ownership.
///
/// It only passes arguments directly to `Command`; image references are never interpolated into a
/// shell. The approved image recipe owns guest provisioning and the returned working directory.
pub struct TartProvider {
    config: TartConfig,
    launched: Mutex<BTreeMap<SessionId, Child>>,
    attached: Mutex<BTreeMap<SessionId, Child>>,
    relay_bootstraps: Mutex<BTreeMap<SessionId, Child>>,
}

impl TartProvider {
    /// Creates a provider from explicit, operator-owned host configuration.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::InvalidRequest`] when command execution limits are out of policy.
    pub fn new(config: TartConfig) -> Result<Self, ProviderError> {
        validate_config(&config)?;
        Ok(Self {
            config,
            launched: Mutex::new(BTreeMap::new()),
            attached: Mutex::new(BTreeMap::new()),
            relay_bootstraps: Mutex::new(BTreeMap::new()),
        })
    }

    fn vm_name(id: &SessionId) -> String {
        format!("remuda-{id}")
    }

    fn execute(&self, arguments: &[&str]) -> Result<String, ProviderError> {
        let mut command = Command::new(&self.config.binary);
        command
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        let mut child = command.spawn().map_err(|error| command_error(&error))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| ProviderError::Unavailable("cannot capture Tart stdout".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| ProviderError::Unavailable("cannot capture Tart stderr".into()))?;
        let output_limit = self.config.output_limit_bytes;
        let stdout_reader = thread::spawn(move || capture_limited(stdout, output_limit));
        let stderr_reader = thread::spawn(move || capture_limited(stderr, output_limit));
        let status = wait_for_exit(&mut child, self.config.command_timeout);
        let timed_out = matches!(status, Ok(None));
        if timed_out || status.is_err() {
            let _ = terminate_process_group(&mut child);
            let _ = child.wait();
        }
        let stdout = join_capture(stdout_reader)?;
        let stderr = join_capture(stderr_reader)?;
        let status = status?;
        if timed_out {
            return Err(ProviderError::Unavailable(format!(
                "tart {} timed out after {} ms{}",
                command_name(arguments),
                self.config.command_timeout.as_millis(),
                stderr_evidence(&stderr)
            )));
        }
        let status = status.expect("completed Tart command has an exit status");
        if !status.success() {
            return Err(ProviderError::Unavailable(format!(
                "tart {} exited with {}{}",
                command_name(arguments),
                status,
                stderr_evidence(&stderr)
            )));
        }
        if stdout.truncated {
            return Err(ProviderError::Unavailable(format!(
                "tart {} stdout exceeds the {} byte capture limit",
                command_name(arguments),
                self.config.output_limit_bytes
            )));
        }
        String::from_utf8(stdout.bytes)
            .map_err(|_| ProviderError::Unavailable("tart returned non-UTF-8 output".into()))
    }

    fn launch(&self, arguments: &[&str]) -> Result<Child, ProviderError> {
        let mut command = Command::new(&self.config.binary);
        command
            .args(arguments)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        let mut child = command.spawn().map_err(|error| command_error(&error))?;
        let observation_window = self.config.command_timeout.min(LAUNCH_OBSERVATION_WINDOW);
        let deadline = Instant::now() + observation_window;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    return Err(ProviderError::Unavailable(format!(
                        "tart {} exited before boot confirmation with {status}",
                        command_name(arguments)
                    )));
                }
                Ok(None) if Instant::now() >= deadline => return Ok(child),
                Ok(None) => thread::sleep(Duration::from_millis(2)),
                Err(error) => {
                    let _ = terminate_process_group(&mut child);
                    let _ = child.wait();
                    return Err(command_error(&error));
                }
            }
        }
    }

    fn remember_launch(&self, id: &SessionId, child: Child) -> Result<(), ProviderError> {
        let previous = self
            .launched
            .lock()
            .map_err(|_| ProviderError::Unavailable("Tart launch registry is unavailable".into()))?
            .insert(id.clone(), child);
        if let Some(mut previous) = previous {
            let _ = terminate_process_group(&mut previous);
            let _ = previous.wait();
        }
        Ok(())
    }

    fn reap_launch(&self, id: &SessionId) -> Result<(), ProviderError> {
        let Some(mut child) = self
            .launched
            .lock()
            .map_err(|_| ProviderError::Unavailable("Tart launch registry is unavailable".into()))?
            .remove(id)
        else {
            return Ok(());
        };
        match wait_for_exit(
            &mut child,
            self.config.command_timeout.min(LAUNCH_OBSERVATION_WINDOW),
        ) {
            Ok(Some(_)) => {}
            Ok(None) => {
                terminate_process_group(&mut child)?;
                child.wait().map_err(|error| command_error(&error))?;
            }
            Err(error) => {
                let _ = terminate_process_group(&mut child);
                let _ = child.wait();
                return Err(error);
            }
        }
        Ok(())
    }

    fn remember_attachment(&self, id: &SessionId, child: Child) -> Result<(), ProviderError> {
        let previous = self
            .attached
            .lock()
            .map_err(|_| {
                ProviderError::Unavailable("Tart attachment registry is unavailable".into())
            })?
            .insert(id.clone(), child);
        if let Some(mut previous) = previous {
            let _ = terminate_process_group(&mut previous);
            let _ = previous.wait();
        }
        Ok(())
    }

    fn reap_attachment(&self, id: &SessionId) -> Result<(), ProviderError> {
        let Some(mut child) = self
            .attached
            .lock()
            .map_err(|_| {
                ProviderError::Unavailable("Tart attachment registry is unavailable".into())
            })?
            .remove(id)
        else {
            return Ok(());
        };
        match wait_for_exit(
            &mut child,
            self.config.command_timeout.min(LAUNCH_OBSERVATION_WINDOW),
        ) {
            Ok(Some(_)) => Ok(()),
            Ok(None) => {
                terminate_process_group(&mut child)?;
                child.wait().map_err(|error| command_error(&error))?;
                Ok(())
            }
            Err(error) => {
                let _ = terminate_process_group(&mut child);
                let _ = child.wait();
                Err(error)
            }
        }
    }

    fn remember_relay_bootstrap(&self, id: &SessionId, child: Child) -> Result<(), ProviderError> {
        let previous = self
            .relay_bootstraps
            .lock()
            .map_err(|_| ProviderError::Unavailable("Tart relay registry is unavailable".into()))?
            .insert(id.clone(), child);
        if let Some(mut previous) = previous {
            let _ = terminate_process_group(&mut previous);
            let _ = previous.wait();
        }
        Ok(())
    }

    fn reap_relay_bootstrap(&self, id: &SessionId) -> Result<(), ProviderError> {
        let Some(mut child) = self
            .relay_bootstraps
            .lock()
            .map_err(|_| ProviderError::Unavailable("Tart relay registry is unavailable".into()))?
            .remove(id)
        else {
            return Ok(());
        };
        match wait_for_exit(
            &mut child,
            self.config.command_timeout.min(LAUNCH_OBSERVATION_WINDOW),
        ) {
            Ok(Some(_)) => Ok(()),
            Ok(None) => {
                terminate_process_group(&mut child)?;
                child.wait().map_err(|error| command_error(&error))?;
                Ok(())
            }
            Err(error) => {
                let _ = terminate_process_group(&mut child);
                let _ = child.wait();
                Err(error)
            }
        }
    }

    fn bootstrap_declared_relay(
        &self,
        name: &str,
        id: &SessionId,
        spec: &SessionSpec,
        attach_token_hash: &remuda_core::AttachTokenHash,
    ) -> Result<bool, ProviderError> {
        let Some(workload) = spec.workload.as_ref() else {
            return Ok(false);
        };
        let created_at_epoch_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX)
            .max(1);
        let expires_at_epoch_ms = spec.bootstrap.as_ref().map_or_else(
            || {
                created_at_epoch_ms.saturating_add(
                    self.config
                        .command_timeout
                        .as_millis()
                        .try_into()
                        .unwrap_or(u64::MAX),
                )
            },
            |bootstrap| bootstrap.metadata().expires_at_epoch_ms,
        );
        let descriptor = remuda_core::LaunchDescriptor::new(
            remuda_core::LAUNCH_DESCRIPTOR_VERSION_V1,
            id.clone(),
            spec.attempt_id.clone(),
            spec.image_digest.clone(),
            created_at_epoch_ms,
            expires_at_epoch_ms,
            self.declared_guest_workspace(spec)?,
            format!("relay-{id}"),
            workload.clone(),
            attach_token_hash.clone(),
            spec.bootstrap.clone(),
            RelayDescriptor::v1(),
        )
        .map_err(|_| {
            ProviderError::InvalidRequest("cannot create private launch descriptor".into())
        })?;
        let mut command = Command::new(&self.config.binary);
        command
            .args(["exec", "-i", name, RELAY_BOOTSTRAP_PATH, "bootstrap"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0);
        let mut child = command.spawn().map_err(|error| command_error(&error))?;
        let stdin = child.stdin.take().ok_or_else(|| {
            ProviderError::Unavailable("cannot capture Tart relay bootstrap stdin".into())
        })?;
        let mut stdout = child.stdout.take().ok_or_else(|| {
            ProviderError::Unavailable("cannot capture Tart relay bootstrap stdout".into())
        })?;
        if let Err(error) = deliver_descriptor_to(stdin, &mut stdout, &descriptor) {
            let _ = terminate_process_group(&mut child);
            let _ = child.wait();
            return Err(ProviderError::Unavailable(error.to_string()));
        }
        self.remember_relay_bootstrap(id, child)?;
        Ok(true)
    }

    fn exists(&self, id: &SessionId) -> Result<bool, ProviderError> {
        Ok(self.list()?.iter().any(|session| &session.id == id))
    }

    fn wait_for_guest_agent(&self, name: &str) -> Result<(), ProviderError> {
        let deadline = Instant::now() + self.config.command_timeout;
        loop {
            match self.execute(&["exec", name, "/usr/bin/true"]) {
                Ok(_) => return Ok(()),
                Err(ProviderError::Unavailable(message)) if message.contains("Guest Agent") => {
                    if Instant::now() >= deadline {
                        return Err(ProviderError::Unavailable(message));
                    }
                    thread::sleep(Duration::from_millis(250));
                }
                Err(error) => return Err(error),
            }
        }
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

    fn declared_guest_workspace(
        &self,
        _spec: &SessionSpec,
    ) -> Result<remuda_core::AbsoluteGuestPath, ProviderError> {
        remuda_core::AbsoluteGuestPath::parse(self.config.guest_cwd.clone()).map_err(|_| {
            ProviderError::InvalidRequest(
                "configured Tart guest workspace must be an absolute guest path".into(),
            )
        })
    }

    fn create(
        &self,
        id: &SessionId,
        spec: &SessionSpec,
        attach_token_hash: &remuda_core::AttachTokenHash,
    ) -> Result<CreatedSession, ProviderError> {
        let name = Self::vm_name(id);
        self.execute(&["clone", &spec.image_digest, &name])?;
        let workspace_arg = spec
            .workspace_root
            .as_ref()
            .map(|root| root.as_path().to_string_lossy().into_owned());
        let mut run_arguments = vec!["run".to_owned(), "--no-graphics".to_owned()];
        if let Some(workspace_root) = workspace_arg.as_deref() {
            run_arguments.push("--dir".into());
            run_arguments.push(workspace_root.into());
        }
        run_arguments.push(name.clone());
        let run_arguments = run_arguments.iter().map(String::as_str).collect::<Vec<_>>();
        let child = match self.launch(&run_arguments) {
            Ok(child) => child,
            Err(error) => {
                let _ = self.execute(&["delete", &name]);
                return Err(error);
            }
        };
        if let Err(error) = self.remember_launch(id, child) {
            let _ = self.execute(&["delete", &name]);
            return Err(error);
        }
        if let Err(error) = self.wait_for_guest_agent(&name) {
            let _ = self.execute(&["delete", &name]);
            let _ = self.reap_launch(id);
            return Err(error);
        }
        let relay_ready = match self.bootstrap_declared_relay(&name, id, spec, attach_token_hash) {
            Ok(ready) => ready,
            Err(error) => {
                let _ = self.execute(&["delete", &name]);
                let _ = self.reap_relay_bootstrap(id);
                let _ = self.reap_launch(id);
                return Err(error);
            }
        };
        Ok(CreatedSession {
            resource_id: name,
            guest_cwd: self.config.guest_cwd.clone(),
            relay_ready,
        })
    }

    fn stop(&self, id: &SessionId) -> Result<(), ProviderError> {
        let name = Self::vm_name(id);
        if !self.exists(id)? {
            return Err(ProviderError::NotFound);
        }
        self.execute(&["stop", &name])?;
        self.reap_attachment(id)?;
        self.reap_relay_bootstrap(id)?;
        self.reap_launch(id)
    }

    fn destroy(&self, id: &SessionId) -> Result<(), ProviderError> {
        let name = Self::vm_name(id);
        if self.exists(id)? {
            self.execute(&["delete", &name])?;
        }
        self.reap_attachment(id)?;
        self.reap_relay_bootstrap(id)?;
        self.reap_launch(id)?;
        Ok(())
    }

    fn list(&self) -> Result<Vec<ProviderSession>, ProviderError> {
        self.execute(&["list"])?
            .lines()
            .filter_map(|line| {
                line.split_whitespace()
                    .find(|token| token.starts_with("remuda-"))
            })
            .filter_map(|name| name.strip_prefix("remuda-"))
            .map(|id| {
                SessionId::parse(id.to_owned())
                    .map(|id| ProviderSession {
                        id,
                        phase: SessionPhase::Running,
                    })
                    .map_err(|_| {
                        ProviderError::Unavailable(
                            "tart list returned an invalid Remuda VM name".into(),
                        )
                    })
            })
            .collect()
    }

    fn poll_events(&self) -> Result<Vec<ProviderEvent>, ProviderError> {
        Ok(vec![])
    }

    fn inspect_relay(&self, id: &SessionId) -> Result<RelayInspection, ProviderError> {
        if !self.exists(id)? {
            return Err(ProviderError::NotFound);
        }
        let name = Self::vm_name(id);
        let output = self.execute(&["exec", &name, RELAY_BOOTSTRAP_PATH, "inspect"])?;
        parse_relay_inspection(&output)
    }

    fn attach(
        &self,
        id: &SessionId,
        attempt_id: &remuda_core::AttemptId,
        launch: Option<&remuda_core::DurableLaunch>,
        attach_token: &remuda_core::AttachToken,
    ) -> Result<remuda_core::ProviderAttachment, ProviderError> {
        let workload = workload_for_attachment(launch, &self.config.guest_cwd)?;
        if !self.exists(id)? {
            return Err(ProviderError::NotFound);
        }
        self.reap_attachment(id)?;
        let name = Self::vm_name(id);
        // `tart exec -i` can remain alive while the guest agent is still booting, which would
        // otherwise make AttachSession acknowledge a transport that cannot carry bytes yet. A
        // bounded one-shot command is the provider-level readiness handshake; only after it
        // succeeds do we expose the long-lived opaque stream to the daemon.
        self.wait_for_guest_agent(&name)?;
        let declared_workload = workload.is_some();
        let mut exec_arguments = vec!["exec".to_owned(), "-i".to_owned(), name.clone()];
        if declared_workload {
            exec_arguments.push(RELAY_BOOTSTRAP_PATH.to_owned());
            exec_arguments.push("attach".to_owned());
        } else {
            exec_arguments.push("/bin/cat".to_owned());
        }
        let exec_arguments = exec_arguments
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let mut command = Command::new(&self.config.binary);
        command
            .args(&exec_arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0);
        let mut child = command.spawn().map_err(|error| command_error(&error))?;
        let mut child_stdin = child
            .stdin
            .take()
            .ok_or_else(|| ProviderError::Unavailable("cannot capture Tart exec stdin".into()))?;
        let mut child_stdout = child
            .stdout
            .take()
            .ok_or_else(|| ProviderError::Unavailable("cannot capture Tart exec stdout".into()))?;
        if declared_workload {
            let request =
                RelayAttachRequest::new(id.clone(), attempt_id.clone(), attach_token.clone());
            if let Err(error) = deliver_and_read_ack(&mut child_stdin, &mut child_stdout, &request)
            {
                let _ = terminate_process_group(&mut child);
                let _ = child.wait();
                return Err(ProviderError::Unavailable(error.to_string()));
            }
        }
        let (client, provider) = UnixStream::pair().map_err(|error| {
            ProviderError::Unavailable(format!("cannot create Tart attach stream: {error}"))
        })?;
        let mut input = provider.try_clone().map_err(|error| {
            ProviderError::Unavailable(format!("cannot clone Tart attach input: {error}"))
        })?;
        let mut output = provider;
        thread::spawn(move || {
            let _ = io::copy(&mut input, &mut child_stdin);
            drop(child_stdin);
        });
        thread::spawn(move || {
            let _ = io::copy(&mut child_stdout, &mut output);
            let _ = output.shutdown(std::net::Shutdown::Both);
        });
        self.remember_attachment(id, child)?;
        Ok(remuda_core::ProviderAttachment {
            attempt_id: attempt_id.clone(),
            stream: client,
        })
    }
}

fn workload_for_attachment(
    launch: Option<&remuda_core::DurableLaunch>,
    configured_workspace: &str,
) -> Result<Option<remuda_core::WorkloadSpec>, ProviderError> {
    let Some(launch) = launch else {
        return Ok(None);
    };
    match &launch.workload {
        remuda_core::DurableWorkload::LegacyCat => Ok(None),
        remuda_core::DurableWorkload::DeclaredV1(workload) => {
            if launch.guest_workspace.as_str() != configured_workspace {
                return Err(ProviderError::InvalidRequest(
                    "durable launch workspace does not match configured Tart guest workspace"
                        .into(),
                ));
            }
            Ok(Some(workload.clone()))
        }
    }
}

fn parse_relay_inspection(output: &str) -> Result<RelayInspection, ProviderError> {
    let line = output.strip_suffix('\n').unwrap_or(output);
    if line.is_empty() || line.contains('\n') || line.contains('\r') {
        return Err(ProviderError::Unavailable(
            "guest relay inspect returned an invalid response shape".into(),
        ));
    }
    let fields = line.split(' ').collect::<Vec<_>>();
    let [kind, version, session_id, attempt_id, relay_identity, phase] = fields.as_slice() else {
        return Err(ProviderError::Unavailable(
            "guest relay inspect returned an invalid response shape".into(),
        ));
    };
    if *kind != "REMUDA_RELAY_INSPECT" || *version != "v1" {
        return Err(ProviderError::Unavailable(
            "guest relay inspect returned an unsupported response version".into(),
        ));
    }
    Ok(RelayInspection {
        session_id: SessionId::parse(*session_id).map_err(|_| {
            ProviderError::Unavailable("guest relay inspect returned an invalid session ID".into())
        })?,
        attempt_id: remuda_core::AttemptId::parse(*attempt_id).map_err(|_| {
            ProviderError::Unavailable("guest relay inspect returned an invalid attempt ID".into())
        })?,
        relay_identity: (*relay_identity).to_owned(),
        phase: GuestRelayPhase::parse(phase).ok_or_else(|| {
            ProviderError::Unavailable("guest relay inspect returned an invalid phase".into())
        })?,
    })
}

struct CapturedOutput {
    bytes: Vec<u8>,
    truncated: bool,
}

fn wait_for_exit(
    child: &mut Child,
    timeout: Duration,
) -> Result<Option<ExitStatus>, ProviderError> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait().map_err(|error| command_error(&error))? {
            return Ok(Some(status));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(2));
    }
}

fn terminate_process_group(child: &mut Child) -> Result<(), ProviderError> {
    kill_process_group(Pid::from_child(child), Signal::KILL).map_err(|error| {
        ProviderError::Unavailable(format!("cannot terminate Tart command: {error}"))
    })
}

fn capture_limited<R: Read>(mut reader: R, limit: usize) -> std::io::Result<CapturedOutput> {
    let mut bytes = Vec::with_capacity(limit.min(4096));
    let mut buffer = [0_u8; 4096];
    let mut truncated = false;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            return Ok(CapturedOutput { bytes, truncated });
        }
        let remaining = limit.saturating_sub(bytes.len());
        let captured = read.min(remaining);
        bytes.extend_from_slice(&buffer[..captured]);
        truncated |= captured < read;
    }
}

fn join_capture(
    reader: thread::JoinHandle<std::io::Result<CapturedOutput>>,
) -> Result<CapturedOutput, ProviderError> {
    reader
        .join()
        .map_err(|_| ProviderError::Unavailable("Tart output reader panicked".into()))?
        .map_err(|error| ProviderError::Unavailable(format!("cannot read Tart output: {error}")))
}

fn command_name<'a>(arguments: &[&'a str]) -> &'a str {
    arguments.first().copied().unwrap_or("command")
}

fn stderr_evidence(output: &CapturedOutput) -> String {
    let evidence = String::from_utf8_lossy(&output.bytes);
    let evidence = evidence.trim();
    if evidence.is_empty() {
        String::new()
    } else if output.truncated {
        format!("; stderr: {evidence} [truncated]")
    } else {
        format!("; stderr: {evidence}")
    }
}

fn command_error(error: &std::io::Error) -> ProviderError {
    ProviderError::Unavailable(format!("cannot execute tart: {error}"))
}

fn validate_config(config: &TartConfig) -> Result<(), ProviderError> {
    if config.command_timeout < MIN_COMMAND_TIMEOUT || config.command_timeout > MAX_COMMAND_TIMEOUT
    {
        return Err(ProviderError::InvalidRequest(
            "Tart command timeout must be from 100 to 300000 ms".into(),
        ));
    }
    if !(MIN_OUTPUT_LIMIT_BYTES..=MAX_OUTPUT_LIMIT_BYTES).contains(&config.output_limit_bytes) {
        return Err(ProviderError::InvalidRequest(
            "Tart output limit must be from 1024 to 1048576 bytes".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use remuda_core::{
        AbsoluteGuestPath, AttemptId, CapabilitySet, DurableLaunch, DurableLaunchStatus,
        DurableWorkload, WorkloadSpec,
    };
    use std::fs;
    use std::io::{Read, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    static TEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

    struct FakeTart {
        directory: PathBuf,
        binary: PathBuf,
    }

    impl FakeTart {
        fn new(script: &str) -> Self {
            let sequence = TEST_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let directory = std::env::temp_dir().join(format!(
                "remuda-tart-test-{}-{sequence}",
                std::process::id()
            ));
            fs::create_dir(&directory).expect("create fake Tart directory");
            let binary = directory.join("fake-tart");
            fs::write(&binary, script).expect("write fake Tart executable");
            fs::set_permissions(&binary, fs::Permissions::from_mode(0o700))
                .expect("make fake Tart executable");
            Self { directory, binary }
        }

        fn config(&self, command_timeout: Duration, output_limit_bytes: usize) -> TartConfig {
            TartConfig {
                binary: self.binary.clone(),
                xcode: "16.4".into(),
                simulator: "ios-18".into(),
                guest_cwd: "/Users/admin/remuda".into(),
                command_timeout,
                output_limit_bytes,
            }
        }

        fn calls(&self) -> String {
            fs::read_to_string(format!("{}.calls", self.binary.display()))
                .expect("fake Tart call log")
        }
    }

    impl Drop for FakeTart {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.directory);
        }
    }

    fn session_id() -> SessionId {
        SessionId::parse("ses_fake_tart").expect("valid session id")
    }

    fn spec() -> SessionSpec {
        SessionSpec {
            attempt_id: AttemptId::parse("att-fake-tart").expect("valid attempt id"),
            idempotency_key: "idem-fake-tart".into(),
            image_digest: "ghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            required_capabilities: CapabilitySet::new(),
            workspace_root: None,
            relocatable: false,
            workload: None,
            bootstrap: None,
        }
    }

    fn declared_launch(workload: WorkloadSpec) -> DurableLaunch {
        DurableLaunch::new(
            DurableWorkload::DeclaredV1(workload),
            remuda_core::LAUNCH_DESCRIPTOR_VERSION_V1,
            remuda_core::RELAY_PROTOCOL_VERSION_V1,
            "relay-ses_fake_tart".into(),
            AbsoluteGuestPath::parse("/Users/admin/remuda").expect("safe guest workspace"),
            DurableLaunchStatus::NotStarted,
        )
        .expect("valid durable launch")
    }

    fn attach_token() -> remuda_core::AttachToken {
        remuda_core::AttachToken::from_random_bytes([24; 32])
    }

    #[test]
    fn session_names_are_scoped_and_reversible() {
        let id = SessionId::new();
        let name = TartProvider::vm_name(&id);
        assert_eq!(name.strip_prefix("remuda-"), Some(id.as_str()));
    }

    #[test]
    fn provider_constructor_rejects_out_of_policy_command_bounds() {
        let fake = FakeTart::new("#!/bin/sh\nexit 0\n");
        let timeout = TartProvider::new(fake.config(Duration::from_millis(99), 1024));
        assert!(matches!(timeout, Err(ProviderError::InvalidRequest(_))));
        let output = TartProvider::new(fake.config(Duration::from_secs(1), 1_048_577));
        assert!(matches!(output, Err(ProviderError::InvalidRequest(_))));
    }

    #[test]
    fn relay_inspection_parser_requires_one_exact_non_secret_v1_line() {
        assert_eq!(
            parse_relay_inspection(
                "REMUDA_RELAY_INSPECT v1 ses_fake_tart att-fake-tart relay-ses_fake_tart ready\n",
            ),
            Ok(RelayInspection {
                session_id: session_id(),
                attempt_id: AttemptId::parse("att-fake-tart").expect("valid attempt"),
                relay_identity: "relay-ses_fake_tart".into(),
                phase: GuestRelayPhase::Ready,
            })
        );
        assert!(matches!(
            parse_relay_inspection("REMUDA_RELAY_INSPECT v1 ses_fake_tart att-fake-tart relay failed\nextra"),
            Err(ProviderError::Unavailable(evidence)) if evidence.contains("shape")
        ));
        assert!(matches!(
            parse_relay_inspection("REMUDA_RELAY_INSPECT v1 ses_fake_tart att-fake-tart relay unknown\n"),
            Err(ProviderError::Unavailable(evidence)) if evidence.contains("phase")
        ));
    }

    #[test]
    fn tart_relay_inspection_uses_only_the_fixed_guest_entrypoint() {
        let fake = FakeTart::new(
            r#"#!/bin/sh
for argument in "$@"; do
  printf '%s\n' "$argument" >> "$0.calls"
done
printf '%s\n' -- >> "$0.calls"
case "$1" in
  list) printf '%s\n' remuda-ses_fake_tart ;;
  exec)
    if [ "$3" = "/usr/local/libexec/remuda-relay" ] && [ "$4" = "inspect" ]; then
      printf '%s\n' 'REMUDA_RELAY_INSPECT v1 ses_fake_tart att-fake-tart relay-ses_fake_tart ready'
    fi
    ;;
esac
"#,
        );
        let provider = TartProvider::new(fake.config(Duration::from_secs(5), 1024))
            .expect("valid Tart config");

        let inspection = provider
            .inspect_relay(&session_id())
            .expect("inspect relay");

        assert_eq!(inspection.session_id, session_id());
        assert_eq!(inspection.phase, GuestRelayPhase::Ready);
        assert!(fake.calls().contains(
            "exec\nremuda-ses_fake_tart\n/usr/local/libexec/remuda-relay\ninspect\n--\n"
        ));
    }

    #[test]
    fn create_uses_exact_argv_and_compensates_an_immediate_run_failure() {
        let fake = FakeTart::new(
            r#"#!/bin/sh
for argument in "$@"; do
  printf '%s\n' "$argument" >> "$0.calls"
done
printf '%s\n' -- >> "$0.calls"
case "$1" in
  clone) exit 0 ;;
  run) exit 23 ;;
  delete) exit 0 ;;
  *) exit 0 ;;
esac
"#,
        );
        let provider = TartProvider::new(fake.config(Duration::from_secs(5), 1024))
            .expect("valid Tart config");

        let error = provider
            .create(
                &session_id(),
                &spec(),
                &remuda_core::AttachTokenHash::from_bytes([18; 32]),
            )
            .expect_err("an immediate Tart run failure must reject the session");

        let ProviderError::Unavailable(evidence) = error else {
            panic!("immediate Tart run failure must be transient infrastructure");
        };
        assert!(
            evidence.contains("exited before boot confirmation"),
            "unexpected Tart failure: {evidence}"
        );
        let calls = fake.calls();
        assert!(calls.contains("clone\nghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nremuda-ses_fake_tart\n--\n"));
        assert!(calls.contains("run\n--no-graphics\nremuda-ses_fake_tart\n--\n"));
        assert!(calls.contains("delete\nremuda-ses_fake_tart\n--\n"));
    }

    #[test]
    fn finite_commands_time_out_without_waiting_for_the_fake_tart() {
        let fake = FakeTart::new(
            r#"#!/bin/sh
if [ "$1" = list ]; then
  printf 'timeout-diagnostic' >&2
  sleep 2
fi
"#,
        );
        let provider = TartProvider::new(fake.config(Duration::from_millis(300), 1024))
            .expect("valid Tart config");
        let started = Instant::now();

        let error = provider.list().expect_err("slow Tart list must time out");

        // The command itself must not wait for the fake's two-second sleep. Leave scheduler
        // margin above the configured 300 ms timeout for a loaded workspace test run.
        assert!(started.elapsed() < Duration::from_millis(1500));
        let ProviderError::Unavailable(evidence) = error else {
            panic!("timeout must be transient infrastructure");
        };
        assert!(evidence.contains("timed out"));
    }

    #[test]
    fn destroy_reaps_the_background_tart_run_process_group() {
        let fake = FakeTart::new(
            r#"#!/bin/sh
for argument in "$@"; do
  printf '%s\n' "$argument" >> "$0.calls"
done
printf '%s\n' -- >> "$0.calls"
case "$1" in
  clone) exit 0 ;;
  run) sleep 5 ;;
  list) printf '%s\n' remuda-ses_fake_tart ;;
  delete) exit 0 ;;
  *) exit 0 ;;
esac
"#,
        );
        let provider = TartProvider::new(fake.config(Duration::from_secs(5), 1024))
            .expect("valid Tart config");
        provider
            .create(
                &session_id(),
                &spec(),
                &remuda_core::AttachTokenHash::from_bytes([18; 32]),
            )
            .expect("long-running Tart run is retained for cleanup");
        let started = Instant::now();

        provider
            .destroy(&session_id())
            .expect("destroy must delete the resource and reap Tart run");

        assert!(started.elapsed() < Duration::from_millis(700));
        assert!(
            fake.calls().contains("delete\nremuda-ses_fake_tart\n--\n"),
            "destroy must issue the exact delete argv"
        );
    }

    #[test]
    fn nonzero_stderr_evidence_is_bounded() {
        let fake = FakeTart::new(
            r#"#!/bin/sh
if [ "$1" = list ]; then
  index=0
  while [ "$index" -lt 2048 ]; do
    printf x >&2
    index=$((index + 1))
  done
  exit 19
fi
"#,
        );
        let provider = TartProvider::new(fake.config(Duration::from_secs(5), 1024))
            .expect("valid Tart config");

        let error = provider.list().expect_err("non-zero Tart list must fail");

        let ProviderError::Unavailable(evidence) = error else {
            panic!("Tart command failure must be transient infrastructure");
        };
        assert!(evidence.contains("tart list exited"), "{evidence}");
        assert!(
            evidence.len() <= 1200,
            "evidence was not bounded: {evidence}"
        );
        assert!(evidence.contains("xxxxxxxxxxxxxxxxxxxxxxxx"));
    }

    #[test]
    fn list_rejects_truncated_stdout_instead_of_reporting_partial_provider_reality() {
        let fake = FakeTart::new(
            r#"#!/bin/sh
if [ "$1" = list ]; then
  index=0
  while [ "$index" -lt 2048 ]; do
    printf x
    index=$((index + 1))
  done
fi
"#,
        );
        let provider = TartProvider::new(fake.config(Duration::from_secs(5), 1024))
            .expect("valid Tart config");

        let error = provider
            .list()
            .expect_err("truncated provider list must not be treated as authoritative");

        let ProviderError::Unavailable(evidence) = error else {
            panic!("truncated provider output must be transient infrastructure");
        };
        assert!(
            evidence.contains("tart list stdout exceeds the 1024 byte capture limit"),
            "{evidence}"
        );
    }

    #[test]
    fn list_reads_managed_vm_names_from_tart_table_rows() {
        let fake = FakeTart::new(
            r#"#!/bin/sh
if [ "$1" = list ]; then
  printf '%s\n' 'Source Name Disk Size Accessed State'
  printf '%s\n' 'local remuda-ses_fake_tart 50 32 now running'
fi
"#,
        );
        let provider = TartProvider::new(fake.config(Duration::from_secs(5), 1024))
            .expect("valid Tart config");

        let sessions = provider.list().expect("Tart table row is authoritative");

        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].id, session_id());
    }

    #[test]
    fn list_rejects_malformed_remuda_names_instead_of_silently_losing_provider_evidence() {
        let fake = FakeTart::new(
            r#"#!/bin/sh
if [ "$1" = list ]; then
  printf '%s\n' remuda-not-a-valid-session-id
fi
"#,
        );
        let provider = TartProvider::new(fake.config(Duration::from_secs(5), 1024))
            .expect("valid Tart config");

        let error = provider
            .list()
            .expect_err("malformed managed VM name must reject provider evidence");

        let ProviderError::Unavailable(evidence) = error else {
            panic!("malformed provider identity must be transient infrastructure");
        };
        assert!(evidence.contains("invalid Remuda VM name"), "{evidence}");
    }

    #[test]
    fn declared_workload_requires_exact_guest_identity_before_streaming_bytes() {
        let fake = FakeTart::new(
            r#"#!/bin/sh
for argument in "$@"; do
  printf '%s\n' "$argument" >> "$0.calls"
done
printf '%s\n' -- >> "$0.calls"
case "$1" in
  clone) exit 0 ;;
  run) sleep 5 ;;
  list) printf '%s\n' remuda-ses_fake_tart ;;
  exec)
    if [ "$3" = "/usr/bin/true" ] || [ "$4" = "/usr/bin/true" ]; then exit 0; fi
    if [ "$4" = "/usr/local/libexec/remuda-relay" ] && [ "$5" = "bootstrap" ]; then
      cat >/dev/null
      printf '%s\n' 'REMUDA_RELAY_READY v1 ses_fake_tart att-fake-tart'
      exit 0
    fi
    if [ "$4" = "/usr/local/libexec/remuda-relay" ] && [ "$5" = "attach" ]; then
      set -- $(dd bs=1 count=4 2>/dev/null | od -An -tu1)
      length=$(( $1 * 16777216 + $2 * 65536 + $3 * 256 + $4 ))
      dd bs=1 count="$length" of=/dev/null 2>/dev/null
      printf '%s\n' 'REMUDA_RELAY_ATTACHED v1 ses_fake_tart att-fake-tart'
      cat
    fi
    ;;
  stop|delete) exit 0 ;;
esac
"#,
        );
        let provider = TartProvider::new(fake.config(Duration::from_secs(5), 1024))
            .expect("valid Tart config");
        let mut workload_spec = spec();
        workload_spec.workload = Some(
            WorkloadSpec::new(vec!["/usr/local/bin/remuda-fixture".into()])
                .expect("valid declared workload"),
        );
        let created = provider
            .create(
                &session_id(),
                &workload_spec,
                &remuda_core::AttachTokenHash::from_bytes([18; 32]),
            )
            .expect("create physical workload fixture");
        assert!(created.relay_ready);
        let launch = declared_launch(workload_spec.workload.clone().expect("declared workload"));
        let token = remuda_core::AttachToken::from_random_bytes([25; 32]);

        let attachment = provider
            .attach(
                &session_id(),
                &AttemptId::parse("att-fake-tart").expect("valid attempt"),
                Some(&launch),
                &token,
            )
            .expect("exact readiness acknowledgement opens the stream");
        let mut input = attachment.stream.try_clone().expect("clone stream");
        let mut output = attachment.stream;
        input.write_all(b"payload").expect("write workload input");
        input
            .shutdown(std::net::Shutdown::Write)
            .expect("half-close workload input");
        let mut bytes = Vec::new();
        output
            .read_to_end(&mut bytes)
            .expect("read workload output");
        assert_eq!(bytes, b"payload");
        provider
            .destroy(&session_id())
            .expect("cleanup workload fixture");
        let calls = fake.calls();
        assert!(calls.contains(
            "exec\n-i\nremuda-ses_fake_tart\n/usr/local/libexec/remuda-relay\nattach\n--\n"
        ));
        assert!(
            !calls.contains(token.as_str()),
            "private raw attach bearer must never enter the Tart argv log"
        );
    }

    #[test]
    fn declared_workload_attachment_uses_durable_argv_after_provider_recreation() {
        let fake = FakeTart::new(
            r#"#!/bin/sh
for argument in "$@"; do
  printf '%s\n' "$argument" >> "$0.calls"
done
printf '%s\n' -- >> "$0.calls"
case "$1" in
  list) printf '%s\n' remuda-ses_fake_tart ;;
  exec)
    if [ "$3" = "/usr/bin/true" ] || [ "$4" = "/usr/bin/true" ]; then exit 0; fi
    if [ "$4" = "/usr/local/libexec/remuda-relay" ] && [ "$5" = "attach" ]; then
      set -- $(dd bs=1 count=4 2>/dev/null | od -An -tu1)
      length=$(( $1 * 16777216 + $2 * 65536 + $3 * 256 + $4 ))
      dd bs=1 count="$length" of=/dev/null 2>/dev/null
      printf '%s\n' 'REMUDA_RELAY_ATTACHED v1 ses_fake_tart att-fake-tart'
      cat
    fi
    ;;
esac
"#,
        );
        let first = TartProvider::new(fake.config(Duration::from_secs(5), 1024))
            .expect("valid first Tart provider");
        drop(first);
        let provider = TartProvider::new(fake.config(Duration::from_secs(5), 1024))
            .expect("valid recreated Tart provider");
        let launch = declared_launch(
            WorkloadSpec::new(vec![
                "/usr/local/bin/remuda-fixture".into(),
                "--once".into(),
            ])
            .expect("valid declared workload"),
        );

        let attachment = provider
            .attach(
                &session_id(),
                &AttemptId::parse("att-fake-tart").expect("valid attempt"),
                Some(&launch),
                &attach_token(),
            )
            .expect("durable launch opens attachment after provider recreation");
        drop(attachment);

        assert!(fake.calls().contains(
            "exec\n-i\nremuda-ses_fake_tart\n/usr/local/libexec/remuda-relay\nattach\n--\n"
        ));
    }

    #[test]
    fn declared_attachment_rejects_a_durable_workspace_from_another_tart_contract() {
        let fake = FakeTart::new("#!/bin/sh\nexit 99\n");
        let provider = TartProvider::new(fake.config(Duration::from_secs(5), 1024))
            .expect("valid Tart provider");
        let launch = DurableLaunch::new(
            DurableWorkload::DeclaredV1(
                WorkloadSpec::new(vec!["/usr/local/bin/remuda-fixture".into()])
                    .expect("valid declared workload"),
            ),
            remuda_core::LAUNCH_DESCRIPTOR_VERSION_V1,
            remuda_core::RELAY_PROTOCOL_VERSION_V1,
            "relay-ses_fake_tart".into(),
            AbsoluteGuestPath::parse("/Users/admin/other-workspace")
                .expect("safe mismatched workspace"),
            DurableLaunchStatus::NotStarted,
        )
        .expect("valid durable launch");

        assert!(matches!(
            provider.attach(
                &session_id(),
                &AttemptId::parse("att-fake-tart").expect("valid attempt"),
                Some(&launch),
                &attach_token(),
            ),
            Err(ProviderError::InvalidRequest(evidence)) if evidence.contains("workspace")
        ));
        assert!(!fake.binary.with_extension("calls").exists());
    }

    #[test]
    fn declared_workload_rejects_a_mismatched_guest_identity() {
        let fake = FakeTart::new(
            r#"#!/bin/sh
case "$1" in
  clone) exit 0 ;;
  run) sleep 5 ;;
  list) printf '%s\n' remuda-ses_fake_tart ;;
  exec)
    if [ "$3" = "/usr/bin/true" ] || [ "$4" = "/usr/bin/true" ]; then exit 0; fi
    if [ "$4" = "/usr/local/libexec/remuda-relay" ] && [ "$5" = "bootstrap" ]; then
      cat >/dev/null
      printf '%s\n' 'REMUDA_RELAY_READY v1 ses_fake_tart att-fake-tart'
      exit 0
    fi
    if [ "$4" = "/usr/local/libexec/remuda-relay" ] && [ "$5" = "attach" ]; then
      set -- $(dd bs=1 count=4 2>/dev/null | od -An -tu1)
      length=$(( $1 * 16777216 + $2 * 65536 + $3 * 256 + $4 ))
      dd bs=1 count="$length" of=/dev/null 2>/dev/null
      printf '%s\n' 'REMUDA_RELAY_ATTACHED v1 ses_other att-fake-tart'
      sleep 5
    fi
    ;;
  stop|delete) exit 0 ;;
esac
"#,
        );
        let provider = TartProvider::new(fake.config(Duration::from_secs(5), 1024))
            .expect("valid Tart config");
        let mut workload_spec = spec();
        workload_spec.workload = Some(
            WorkloadSpec::new(vec!["/usr/local/bin/remuda-fixture".into()])
                .expect("valid declared workload"),
        );
        provider
            .create(
                &session_id(),
                &workload_spec,
                &remuda_core::AttachTokenHash::from_bytes([18; 32]),
            )
            .expect("create physical workload fixture");
        let launch = declared_launch(workload_spec.workload.clone().expect("declared workload"));

        let error = provider
            .attach(
                &session_id(),
                &AttemptId::parse("att-fake-tart").expect("valid attempt"),
                Some(&launch),
                &attach_token(),
            )
            .expect_err("mismatched readiness identity must fail closed");
        assert!(
            matches!(error, ProviderError::Unavailable(evidence) if evidence.contains("did not match"))
        );
        provider
            .destroy(&session_id())
            .expect("cleanup mismatched workload fixture");
    }
}
