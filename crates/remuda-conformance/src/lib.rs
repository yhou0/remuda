//! Decode-only validation for the public, language-neutral Remuda conformance corpus.

#![forbid(unsafe_code)]

use remuda_wire::{
    V2WireError, parse_v2_request, parse_v2_request_length, parse_v2_response,
    validate_v2_response_request_id,
};
use remudad::{Daemon, MemoryStore, MockProvider, handle_connection};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// One successful decode-only corpus validation summary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecodeOnlyReport {
    /// Number of validated manifest fixtures.
    pub fixture_count: usize,
}

/// Validates every currently supported fixture in a public corpus root.
///
/// # Errors
///
/// Returns a non-secret description identifying the manifest fixture that failed validation.
pub fn decode_only(root: impl AsRef<Path>) -> Result<DecodeOnlyReport, String> {
    let root = root.as_ref();
    let manifest_path = root.join("manifest.json");
    let manifest = fs::read_to_string(&manifest_path)
        .map_err(|error| format!("read {}: {error}", manifest_path.display()))?;
    let manifest: Manifest = serde_json::from_str(&manifest)
        .map_err(|error| format!("decode {}: {error}", manifest_path.display()))?;
    if manifest.schema_version != 1 || manifest.protocol.major != 2 || manifest.protocol.minor != 0
    {
        return Err("unsupported conformance manifest version".into());
    }
    if manifest.fixtures.is_empty() {
        return Err("conformance manifest contains no fixtures".into());
    }
    for fixture in &manifest.fixtures {
        validate_fixture(root, fixture)?;
    }
    Ok(DecodeOnlyReport {
        fixture_count: manifest.fixtures.len(),
    })
}

/// Executes the public capacity scenario through the real daemon UDS handler and Mock provider.
///
/// # Errors
///
/// Returns a non-secret failure when the public corpus, UDS negotiation, daemon response, or
/// provider-side-effect assertion does not match the pinned scenario.
pub fn mock_daemon_capacity_scenario(root: impl AsRef<Path>) -> Result<(), String> {
    let root = root.as_ref();
    decode_only(root)?;
    let bytes = fs::read(root.join("scenarios/capacity-busy.json"))
        .map_err(|error| format!("read capacity scenario: {error}"))?;
    validate_decision_scenario(&bytes).map_err(|error| format!("capacity scenario: {error}"))?;
    let scenario: DecisionScenario = serde_json::from_slice(&bytes)
        .map_err(|error| format!("decode capacity scenario: {error}"))?;

    let provider = MockProvider::default();
    let daemon = Daemon::new(provider.clone(), MemoryStore::default(), 1);
    let first = call_mock_daemon_start(
        &daemon,
        "cf-capacity-first",
        "att-cf-capacity-first",
        "cf-capacity-first-001",
    )?;
    if !first.ok || first.error.is_some() {
        return Err("capacity scenario first StartSession was not accepted".into());
    }
    let second = call_mock_daemon_start(
        &daemon,
        "cf-capacity-second",
        "att-cf-capacity-second",
        &scenario.request.idempotency_key,
    )?;
    let error = second
        .error
        .filter(|_| !second.ok && second.body.is_none())
        .ok_or("capacity scenario second StartSession was not an operation error")?;
    if error.operation != scenario.request.operation
        || error.class != scenario.outcome.class
        || error.code != "capacity_busy"
        || error.retryable
        || provider.create_calls() != 1
    {
        return Err(format!(
            "capacity scenario daemon result did not match the pinned outcome: operation={} class={} code={} retryable={} creates={}",
            error.operation,
            error.class,
            error.code,
            error.retryable,
            provider.create_calls()
        ));
    }
    Ok(())
}

/// Executes the public author-actionable replay scenario through the real daemon UDS handler.
///
/// # Errors
///
/// Returns a non-secret failure when the corpus, UDS negotiation, typed replay conflict, or
/// provider-side-effect assertion differs from the pinned scenario.
pub fn mock_daemon_author_actionable_scenario(root: impl AsRef<Path>) -> Result<(), String> {
    let root = root.as_ref();
    decode_only(root)?;
    let bytes = fs::read(root.join("scenarios/author-actionable.json"))
        .map_err(|error| format!("read author-actionable scenario: {error}"))?;
    validate_decision_scenario(&bytes)
        .map_err(|error| format!("author-actionable scenario: {error}"))?;
    let scenario: DecisionScenario = serde_json::from_slice(&bytes)
        .map_err(|error| format!("decode author-actionable scenario: {error}"))?;

    let provider = MockProvider::default();
    let daemon = Daemon::new(provider.clone(), MemoryStore::default(), 2);
    let first = call_mock_daemon_start(
        &daemon,
        "cf-author-first",
        "att-cf-author-first",
        &scenario.request.idempotency_key,
    )?;
    if !first.ok || first.error.is_some() {
        return Err("author-actionable first StartSession was not accepted".into());
    }
    let replay = call_mock_daemon_start(
        &daemon,
        "cf-author-replay",
        "att-cf-author-replay",
        &scenario.request.idempotency_key,
    )?;
    let error = replay
        .error
        .filter(|_| !replay.ok && replay.body.is_none())
        .ok_or("author-actionable replay was not an operation error")?;
    if error.operation != scenario.request.operation
        || error.class != scenario.outcome.class
        || error.code != "idempotency_conflict"
        || error.retryable
        || provider.create_calls() != 1
    {
        return Err(format!(
            "author-actionable replay did not match the pinned outcome: operation={} class={} code={} retryable={} creates={}",
            error.operation,
            error.class,
            error.code,
            error.retryable,
            provider.create_calls()
        ));
    }
    Ok(())
}

/// Executes every currently UDS-backed public mock-daemon scenario.
///
/// # Errors
///
/// Returns the first non-secret scenario validation failure.
pub fn mock_daemon_scenarios(root: impl AsRef<Path>) -> Result<(), String> {
    let root = root.as_ref();
    mock_daemon_capacity_scenario(root)?;
    mock_daemon_author_actionable_scenario(root)
}

/// Executes the incompatible-Hello fixture against a separately spawned mock daemon process.
///
/// # Errors
///
/// Returns a non-secret failure when an incompatible initial Hello is not rejected without a
/// session side effect.
pub fn mock_daemon_process_hello_incompatible_scenario(
    root: impl AsRef<Path>,
    daemon_binary: impl AsRef<Path>,
) -> Result<(), String> {
    let root = root.as_ref();
    decode_only(root)?;
    let bytes = fs::read(root.join("wire/malformed/hello-unsupported-version.json"))
        .map_err(|error| format!("read incompatible Hello fixture: {error}"))?;
    if parse_v2_request(&bytes).err().map(V2WireError::code) != Some("protocol_incompatible") {
        return Err("incompatible Hello fixture did not reject as protocol-incompatible".into());
    }
    let mut daemon = ProcessDaemon::start(daemon_binary.as_ref(), 1)?;
    let mut client = UnixStream::connect(daemon.socket_path())
        .map_err(|error| format!("connect process daemon incompatible Hello: {error}"))?;
    let fixture =
        std::str::from_utf8(&bytes).map_err(|_| "incompatible Hello fixture is not UTF-8")?;
    write_control_frame(&mut client, fixture)?;
    client
        .shutdown(Shutdown::Write)
        .map_err(|error| format!("finish incompatible Hello request: {error}"))?;
    let response = read_control_frame(&mut client)?;
    let response =
        parse_v2_response(&response).map_err(|_| "incompatible Hello response was invalid")?;
    let error = response
        .error
        .filter(|_| !response.ok && response.body.is_none())
        .ok_or("incompatible Hello did not return an operation error")?;
    if error.operation != "Hello"
        || error.phase != "wire"
        || error.class != "author_actionable"
        || error.retryable
        || error.code != "protocol_incompatible"
    {
        return Err("incompatible Hello returned an unexpected typed outcome".into());
    }
    if read_process_daemon_sessions(daemon.socket_path())?.contains("OK\tSESSION") {
        return Err("incompatible Hello allocated a durable session".into());
    }
    daemon.assert_running()
}

/// Executes the capacity scenario against a separately spawned `remudad --provider mock` process.
///
/// # Errors
///
/// Returns a non-secret failure when the supplied daemon binary cannot serve the pinned public
/// capacity scenario or leaves more than one public session record.
pub fn mock_daemon_process_capacity_scenario(
    root: impl AsRef<Path>,
    daemon_binary: impl AsRef<Path>,
) -> Result<(), String> {
    let root = root.as_ref();
    decode_only(root)?;
    let bytes = fs::read(root.join("scenarios/capacity-busy.json"))
        .map_err(|error| format!("read capacity scenario: {error}"))?;
    validate_decision_scenario(&bytes).map_err(|error| format!("capacity scenario: {error}"))?;
    let scenario: DecisionScenario = serde_json::from_slice(&bytes)
        .map_err(|error| format!("decode capacity scenario: {error}"))?;
    let mut daemon = ProcessDaemon::start(daemon_binary.as_ref(), 1)?;
    let first = call_process_daemon_start(
        daemon.socket_path(),
        "cf-process-capacity-first",
        "att-cf-process-capacity-first",
        "cf-process-capacity-first-001",
    )?;
    if !first.ok || first.error.is_some() {
        return Err("process capacity scenario first StartSession was not accepted".into());
    }
    let second = call_process_daemon_start(
        daemon.socket_path(),
        "cf-process-capacity-second",
        "att-cf-process-capacity-second",
        &scenario.request.idempotency_key,
    )?;
    let error = second
        .error
        .filter(|_| !second.ok && second.body.is_none())
        .ok_or("process capacity scenario second StartSession was not an operation error")?;
    if error.operation != scenario.request.operation
        || error.class != scenario.outcome.class
        || error.code != "capacity_busy"
        || error.retryable
    {
        return Err("process capacity scenario returned an unexpected typed outcome".into());
    }
    let sessions = read_process_daemon_sessions(daemon.socket_path())?;
    if sessions.matches("OK\tSESSION").count() != 1 {
        return Err("process capacity scenario did not retain exactly one session".into());
    }
    daemon.assert_running()
}

/// Executes the immutable replay scenario against a separately spawned mock daemon process.
///
/// # Errors
///
/// Returns a non-secret failure when the supplied daemon binary does not reject a changed attempt
/// under the pinned idempotency key or exposes more than one public session record.
pub fn mock_daemon_process_author_actionable_scenario(
    root: impl AsRef<Path>,
    daemon_binary: impl AsRef<Path>,
) -> Result<(), String> {
    let root = root.as_ref();
    decode_only(root)?;
    let bytes = fs::read(root.join("scenarios/author-actionable.json"))
        .map_err(|error| format!("read author-actionable scenario: {error}"))?;
    validate_decision_scenario(&bytes)
        .map_err(|error| format!("author-actionable scenario: {error}"))?;
    let scenario: DecisionScenario = serde_json::from_slice(&bytes)
        .map_err(|error| format!("decode author-actionable scenario: {error}"))?;
    let mut daemon = ProcessDaemon::start(daemon_binary.as_ref(), 2)?;
    let first = call_process_daemon_start(
        daemon.socket_path(),
        "cf-process-author-first",
        "att-cf-process-author-first",
        &scenario.request.idempotency_key,
    )?;
    if !first.ok || first.error.is_some() {
        return Err("process author-actionable first StartSession was not accepted".into());
    }
    let replay = call_process_daemon_start(
        daemon.socket_path(),
        "cf-process-author-replay",
        "att-cf-process-author-replay",
        &scenario.request.idempotency_key,
    )?;
    let error = replay
        .error
        .filter(|_| !replay.ok && replay.body.is_none())
        .ok_or("process author-actionable replay was not an operation error")?;
    if error.operation != scenario.request.operation
        || error.class != scenario.outcome.class
        || error.code != "idempotency_conflict"
        || error.retryable
    {
        return Err("process author-actionable replay returned an unexpected typed outcome".into());
    }
    let sessions = read_process_daemon_sessions(daemon.socket_path())?;
    if sessions.matches("OK\tSESSION").count() != 1 {
        return Err("process author-actionable replay did not retain exactly one session".into());
    }
    daemon.assert_running()
}

/// Executes the pinned `StartSession` response-loss replay against a daemon process.
///
/// # Errors
///
/// Returns a non-secret failure when the daemon does not retain and replay the one immutable
/// session after the caller deliberately abandons the first response.
pub fn mock_daemon_process_response_loss_scenario(
    root: impl AsRef<Path>,
    daemon_binary: impl AsRef<Path>,
) -> Result<(), String> {
    let root = root.as_ref();
    decode_only(root)?;
    let bytes = fs::read(root.join("scenarios/start-response-loss.json"))
        .map_err(|error| format!("read response-loss scenario: {error}"))?;
    validate_response_loss_scenario(&bytes)
        .map_err(|error| format!("response-loss scenario: {error}"))?;
    let scenario: ResponseLossScenario = serde_json::from_slice(&bytes)
        .map_err(|error| format!("decode response-loss scenario: {error}"))?;
    let mut daemon = ProcessDaemon::start(daemon_binary.as_ref(), 2)?;
    send_process_daemon_start_without_response(
        daemon.socket_path(),
        "cf-process-loss-first",
        &scenario.request.attempt_id,
        &scenario.request.idempotency_key,
    )?;
    let replay = call_process_daemon_start(
        daemon.socket_path(),
        "cf-process-loss-replay",
        &scenario.request.attempt_id,
        &scenario.request.idempotency_key,
    )?;
    let session_id = replay
        .body
        .as_ref()
        .filter(|_| replay.ok && replay.error.is_none())
        .and_then(|body| body.get("session_id"))
        .and_then(serde_json::Value::as_str)
        .ok_or("response-loss replay did not return a session ID")?;
    let sessions = read_process_daemon_sessions(daemon.socket_path())?;
    if sessions.matches("OK\tSESSION").count() != 1 || !sessions.contains(session_id) {
        return Err("response-loss replay did not retain the one returned session".into());
    }
    daemon.assert_running()
}

/// Executes the pinned daemon-restart replay against two sequential daemon processes.
///
/// # Errors
///
/// Returns a non-secret failure when a restarted daemon does not replay the original durable
/// session or exposes duplicate public session records.
pub fn mock_daemon_process_restart_scenario(
    root: impl AsRef<Path>,
    daemon_binary: impl AsRef<Path>,
) -> Result<(), String> {
    let root = root.as_ref();
    let daemon_binary = daemon_binary.as_ref();
    decode_only(root)?;
    let bytes = fs::read(root.join("scenarios/daemon-restart.json"))
        .map_err(|error| format!("read restart scenario: {error}"))?;
    validate_restart_scenario(&bytes).map_err(|error| format!("restart scenario: {error}"))?;
    let scenario: RestartScenario = serde_json::from_slice(&bytes)
        .map_err(|error| format!("decode restart scenario: {error}"))?;
    let mut daemon = ProcessDaemon::start(daemon_binary, 2)?;
    let first = call_process_daemon_start(
        daemon.socket_path(),
        "cf-process-restart-first",
        &scenario.request.attempt_id,
        &scenario.request.idempotency_key,
    )?;
    let first_session_id = response_session_id(&first)
        .ok_or("restart scenario first StartSession did not return a session ID")?
        .to_owned();
    let directory = daemon.take_restart_directory()?;
    drop(daemon);
    let mut restarted = ProcessDaemon::start_in_directory(daemon_binary, directory, 2)?;
    let replay = call_process_daemon_start(
        restarted.socket_path(),
        "cf-process-restart-replay",
        &scenario.request.attempt_id,
        &scenario.request.idempotency_key,
    )?;
    if response_session_id(&replay) != Some(first_session_id.as_str()) {
        return Err("restart replay did not return the original session ID".into());
    }
    let sessions = read_process_daemon_sessions(restarted.socket_path())?;
    if sessions.matches("OK\tSESSION").count() != 1 || !sessions.contains(&first_session_id) {
        return Err("restart replay did not retain exactly one original session".into());
    }
    restarted.assert_running()
}

/// Executes the pinned `StopSession` response-loss replay against a daemon process.
///
/// # Errors
///
/// Returns a non-secret failure when replaying a Stop after abandoning its first response does not
/// return the same terminal record without creating a duplicate public session.
pub fn mock_daemon_process_stop_loss_scenario(
    root: impl AsRef<Path>,
    daemon_binary: impl AsRef<Path>,
) -> Result<(), String> {
    let root = root.as_ref();
    decode_only(root)?;
    let bytes = fs::read(root.join("scenarios/stop-response-loss.json"))
        .map_err(|error| format!("read stop-loss scenario: {error}"))?;
    validate_stop_loss_scenario(&bytes).map_err(|error| format!("stop-loss scenario: {error}"))?;
    let mut daemon = ProcessDaemon::start(daemon_binary.as_ref(), 2)?;
    let started = call_process_daemon_start(
        daemon.socket_path(),
        "cf-process-stop-loss-start",
        "att-cf-stop-loss",
        "cf-stop-loss-001",
    )?;
    let session_id = response_session_id(&started)
        .ok_or("stop-loss StartSession did not return a session ID")?
        .to_owned();
    send_process_daemon_stop_without_response(
        daemon.socket_path(),
        "cf-process-stop-loss-first",
        &session_id,
    )?;
    let replay = call_process_daemon_stop(
        daemon.socket_path(),
        "cf-process-stop-loss-replay",
        &session_id,
    )?;
    let phase = replay
        .body
        .as_ref()
        .filter(|_| replay.ok && replay.error.is_none())
        .and_then(|body| body.get("phase"))
        .and_then(serde_json::Value::as_str);
    if phase != Some("destroyed") {
        return Err("stop-loss replay did not return destroyed phase".into());
    }
    let sessions = read_process_daemon_sessions(daemon.socket_path())?;
    if sessions.matches("OK\tSESSION").count() != 1 || !sessions.contains(&session_id) {
        return Err("stop-loss replay did not retain the one terminal session record".into());
    }
    daemon.assert_running()
}

/// Executes the pinned binary attach echo and half-close scenario against a daemon process.
///
/// # Errors
///
/// Returns a non-secret failure when the daemon does not preserve the fixture's opaque bytes or
/// acknowledge the caller half-close with the declared zero frame.
pub fn mock_daemon_process_attach_scenario(
    root: impl AsRef<Path>,
    daemon_binary: impl AsRef<Path>,
) -> Result<(), String> {
    let root = root.as_ref();
    decode_only(root)?;
    let bytes = fs::read(root.join("scenarios/attach-echo.json"))
        .map_err(|error| format!("read attach scenario: {error}"))?;
    validate_attach_scenario(&bytes).map_err(|error| format!("attach scenario: {error}"))?;
    let scenario: AttachScenario = serde_json::from_slice(&bytes)
        .map_err(|error| format!("decode attach scenario: {error}"))?;
    let payload = decode_hex(&scenario.request.payload_hex)
        .ok_or("attach scenario payload is not lowercase hex")?;
    let mut daemon = ProcessDaemon::start(daemon_binary.as_ref(), 2)?;
    let started = call_process_daemon_start(
        daemon.socket_path(),
        "cf-process-attach-start",
        "att-cf-attach",
        "cf-attach-001",
    )?;
    let session_id = response_session_id(&started)
        .ok_or("attach scenario StartSession did not return a session ID")?
        .to_owned();
    let attempt_id = response_field(&started, "attempt_id")
        .ok_or("attach scenario StartSession did not return an attempt ID")?
        .to_owned();
    let token = response_field(&started, "attach_token")
        .ok_or("attach scenario StartSession did not return an attach token")?
        .to_owned();
    let mut stream =
        connect_process_daemon_attach(daemon.socket_path(), &session_id, &attempt_id, &token)?;
    write_attach_frame(&mut stream, &payload)?;
    write_attach_frame(&mut stream, &[])?;
    if read_attach_frame(&mut stream)? != payload || !read_attach_frame(&mut stream)?.is_empty() {
        return Err("attach scenario did not preserve bytes or half-close frame".into());
    }
    let mut eof = [0_u8; 1];
    if stream
        .read(&mut eof)
        .map_err(|error| format!("read attach EOF: {error}"))?
        != 0
    {
        return Err("attach scenario stream did not close after half-close".into());
    }
    daemon.assert_running()
}

/// Executes the pinned attach detach/reconnect scenario against a daemon process.
///
/// # Errors
///
/// Returns a non-secret failure when the same runtime identity cannot reattach after a clean
/// half-close or when the public session set forks.
pub fn mock_daemon_process_attach_reconnect_scenario(
    root: impl AsRef<Path>,
    daemon_binary: impl AsRef<Path>,
) -> Result<(), String> {
    let root = root.as_ref();
    decode_only(root)?;
    let bytes = fs::read(root.join("scenarios/attach-reconnect.json"))
        .map_err(|error| format!("read attach-reconnect scenario: {error}"))?;
    validate_attach_reconnect_scenario(&bytes)
        .map_err(|error| format!("attach-reconnect scenario: {error}"))?;
    let mut daemon = ProcessDaemon::start(daemon_binary.as_ref(), 2)?;
    let started = call_process_daemon_start(
        daemon.socket_path(),
        "cf-process-attach-reconnect-start",
        "att-cf-attach-reconnect",
        "cf-attach-reconnect-001",
    )?;
    let session_id = response_session_id(&started)
        .ok_or("attach-reconnect StartSession did not return a session ID")?
        .to_owned();
    let attempt_id = response_field(&started, "attempt_id")
        .ok_or("attach-reconnect StartSession did not return an attempt ID")?
        .to_owned();
    let token = response_field(&started, "attach_token")
        .ok_or("attach-reconnect StartSession did not return an attach token")?
        .to_owned();
    let first =
        connect_process_daemon_attach(daemon.socket_path(), &session_id, &attempt_id, &token)?;
    finish_attach_half_close(first)?;
    let reattached =
        connect_process_daemon_attach(daemon.socket_path(), &session_id, &attempt_id, &token)?;
    finish_attach_half_close(reattached)?;
    let sessions = read_process_daemon_sessions(daemon.socket_path())?;
    if sessions.matches("OK\tSESSION").count() != 1 || !sessions.contains(&session_id) {
        return Err("attach-reconnect scenario did not retain one original session".into());
    }
    daemon.assert_running()
}

/// Executes the pinned attach credential-rejection scenario against a daemon process.
///
/// # Errors
///
/// Returns a non-secret failure when a wrong attach credential receives workload bytes or changes
/// the durable session before its typed rejection.
pub fn mock_daemon_process_attach_rejection_scenario(
    root: impl AsRef<Path>,
    daemon_binary: impl AsRef<Path>,
) -> Result<(), String> {
    let root = root.as_ref();
    let bytes = fs::read(root.join("scenarios/attach-wrong-token.json"))
        .map_err(|error| format!("read attach rejection scenario: {error}"))?;
    validate_attach_rejection_scenario(&bytes)
        .map_err(|error| format!("attach rejection scenario: {error}"))?;
    let mut daemon = ProcessDaemon::start(daemon_binary.as_ref(), 2)?;
    let started = call_process_daemon_start(
        daemon.socket_path(),
        "cf-process-attach-rejection-start",
        "att-cf-attach-rejection",
        "cf-attach-rejection-001",
    )?;
    let session_id = response_session_id(&started)
        .ok_or("attach rejection StartSession did not return a session ID")?
        .to_owned();
    let attempt_id = response_field(&started, "attempt_id")
        .ok_or("attach rejection StartSession did not return an attempt ID")?
        .to_owned();
    let token = response_field(&started, "attach_token")
        .ok_or("attach rejection StartSession did not return an attach token")?;
    let first = if token.as_bytes().first() == Some(&b'a') {
        "b"
    } else {
        "a"
    };
    let wrong_token = format!("{first}{}", &token[1..]);
    let mut stream = UnixStream::connect(daemon.socket_path())
        .map_err(|error| format!("connect process daemon rejected AttachSession: {error}"))?;
    write_control_frame(
        &mut stream,
        r#"{"protocol":{"major":2,"minor":0},"request_id":"cf-process-attach-rejection-hello","operation":"Hello","body":{"client_name":"remuda-conformance","supported_versions":[{"major":2,"minor":0}]}}"#,
    )?;
    if !parse_v2_response(&read_control_frame(&mut stream)?)
        .map_err(|_| "attach rejection Hello response was invalid")?
        .ok
    {
        return Err("attach rejection Hello negotiation failed".into());
    }
    let request = format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"cf-process-attach-rejection","operation":"AttachSession","body":{{"session_id":"{session_id}","attempt_id":"{attempt_id}","attach_token":"{wrong_token}"}}}}"#
    );
    write_control_frame(&mut stream, &request)?;
    stream
        .shutdown(Shutdown::Write)
        .map_err(|error| format!("finish rejected AttachSession request: {error}"))?;
    let response = parse_v2_response(&read_control_frame(&mut stream)?)
        .map_err(|_| "attach rejection response was invalid")?;
    let error = response
        .error
        .filter(|_| !response.ok && response.body.is_none())
        .ok_or("wrong attach credential did not return an operation error")?;
    if error.operation != "AttachSession"
        || error.class != "author_actionable"
        || error.retryable
        || error.code != "attach_rejected"
    {
        return Err("wrong attach credential returned an unexpected typed outcome".into());
    }
    let mut extra = [0_u8; 1];
    if stream
        .read(&mut extra)
        .map_err(|error| format!("read rejected AttachSession EOF: {error}"))?
        != 0
    {
        return Err("wrong attach credential delivered workload bytes".into());
    }
    if read_process_daemon_sessions(daemon.socket_path())?
        .matches("OK\tSESSION")
        .count()
        != 1
    {
        return Err("wrong attach credential changed durable session cardinality".into());
    }
    daemon.assert_running()
}

/// Executes the pinned attach attempt-identity rejection scenario against a daemon process.
///
/// # Errors
///
/// Returns a non-secret failure when a correct credential paired with a wrong attempt identity
/// receives workload bytes or changes the durable session before its typed rejection.
pub fn mock_daemon_process_attach_identity_rejection_scenario(
    root: impl AsRef<Path>,
    daemon_binary: impl AsRef<Path>,
) -> Result<(), String> {
    let root = root.as_ref();
    let bytes = fs::read(root.join("scenarios/attach-wrong-attempt.json"))
        .map_err(|error| format!("read attach identity rejection scenario: {error}"))?;
    validate_attach_identity_rejection_scenario(&bytes)
        .map_err(|error| format!("attach identity rejection scenario: {error}"))?;
    let mut daemon = ProcessDaemon::start(daemon_binary.as_ref(), 2)?;
    let started = call_process_daemon_start(
        daemon.socket_path(),
        "cf-process-attach-identity-rejection-start",
        "att-cf-attach-identity-rejection",
        "cf-attach-identity-rejection-001",
    )?;
    let session_id = response_session_id(&started)
        .ok_or("attach identity rejection StartSession did not return a session ID")?;
    let token = response_field(&started, "attach_token")
        .ok_or("attach identity rejection StartSession did not return an attach token")?;
    let mut stream = UnixStream::connect(daemon.socket_path())
        .map_err(|error| format!("connect process daemon rejected attach identity: {error}"))?;
    write_control_frame(
        &mut stream,
        r#"{"protocol":{"major":2,"minor":0},"request_id":"cf-process-attach-identity-rejection-hello","operation":"Hello","body":{"client_name":"remuda-conformance","supported_versions":[{"major":2,"minor":0}]}}"#,
    )?;
    if !parse_v2_response(&read_control_frame(&mut stream)?)
        .map_err(|_| "attach identity rejection Hello response was invalid")?
        .ok
    {
        return Err("attach identity rejection Hello negotiation failed".into());
    }
    let request = format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"cf-process-attach-identity-rejection","operation":"AttachSession","body":{{"session_id":"{session_id}","attempt_id":"att-cf-wrong-identity","attach_token":"{token}"}}}}"#
    );
    write_control_frame(&mut stream, &request)?;
    stream
        .shutdown(Shutdown::Write)
        .map_err(|error| format!("finish rejected attach identity request: {error}"))?;
    let response = parse_v2_response(&read_control_frame(&mut stream)?)
        .map_err(|_| "attach identity rejection response was invalid")?;
    let error = response
        .error
        .filter(|_| !response.ok && response.body.is_none())
        .ok_or("wrong attach identity did not return an operation error")?;
    if error.operation != "AttachSession"
        || error.class != "author_actionable"
        || error.retryable
        || error.code != "attach_rejected"
    {
        return Err("wrong attach identity returned an unexpected typed outcome".into());
    }
    let mut extra = [0_u8; 1];
    if stream
        .read(&mut extra)
        .map_err(|error| format!("read rejected attach identity EOF: {error}"))?
        != 0
    {
        return Err("wrong attach identity delivered workload bytes".into());
    }
    if read_process_daemon_sessions(daemon.socket_path())?
        .matches("OK\tSESSION")
        .count()
        != 1
    {
        return Err("wrong attach identity changed durable session cardinality".into());
    }
    daemon.assert_running()
}

/// Executes every currently daemon-process-backed public mock scenario.
///
/// # Errors
///
/// Returns the first non-secret process scenario failure.
pub fn mock_daemon_process_scenarios(
    root: impl AsRef<Path>,
    daemon_binary: impl AsRef<Path>,
) -> Result<(), String> {
    let root = root.as_ref();
    let daemon_binary = daemon_binary.as_ref();
    mock_daemon_process_hello_incompatible_scenario(root, daemon_binary)?;
    mock_daemon_process_capacity_scenario(root, daemon_binary)?;
    mock_daemon_process_author_actionable_scenario(root, daemon_binary)?;
    mock_daemon_process_response_loss_scenario(root, daemon_binary)?;
    mock_daemon_process_restart_scenario(root, daemon_binary)?;
    mock_daemon_process_stop_loss_scenario(root, daemon_binary)?;
    mock_daemon_process_attach_scenario(root, daemon_binary)?;
    mock_daemon_process_attach_reconnect_scenario(root, daemon_binary)?;
    mock_daemon_process_attach_rejection_scenario(root, daemon_binary)?;
    mock_daemon_process_attach_identity_rejection_scenario(root, daemon_binary)
}

struct ProcessDaemon {
    child: Child,
    directory: PathBuf,
    socket: PathBuf,
    cleanup_directory: bool,
}

impl ProcessDaemon {
    fn start(daemon_binary: &Path, max_sessions: usize) -> Result<Self, String> {
        let directory = create_process_directory()?;
        Self::start_in_directory(daemon_binary, directory, max_sessions)
    }

    fn start_in_directory(
        daemon_binary: &Path,
        directory: PathBuf,
        max_sessions: usize,
    ) -> Result<Self, String> {
        let socket = directory.join("remudad.sock");
        let state = directory.join("state");
        let child = Command::new(daemon_binary)
            .args(["serve", "--provider", "mock", "--state-dir"])
            .arg(state)
            .arg("--socket")
            .arg(&socket)
            .arg("--max-sessions")
            .arg(max_sessions.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("spawn mock daemon process: {error}"))?;
        let mut daemon = Self {
            child,
            directory,
            socket,
            cleanup_directory: true,
        };
        daemon.wait_for_socket()?;
        Ok(daemon)
    }

    fn socket_path(&self) -> &Path {
        &self.socket
    }

    fn wait_for_socket(&mut self) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(status) = self
                .child
                .try_wait()
                .map_err(|error| format!("observe mock daemon startup: {error}"))?
            {
                return Err(format!(
                    "mock daemon exited during startup with {status}: {}",
                    self.stderr()
                ));
            }
            if UnixStream::connect(&self.socket).is_ok() {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("mock daemon did not create its UDS socket before timeout".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn assert_running(&mut self) -> Result<(), String> {
        self.child
            .try_wait()
            .map_err(|error| format!("observe mock daemon process: {error}"))?
            .map_or(Ok(()), |status| {
                Err(format!(
                    "mock daemon process exited unexpectedly with {status}"
                ))
            })
    }

    fn take_restart_directory(&mut self) -> Result<PathBuf, String> {
        if self.child.try_wait().ok().flatten().is_none() {
            self.child
                .kill()
                .map_err(|error| format!("terminate daemon for restart: {error}"))?;
            self.child
                .wait()
                .map_err(|error| format!("reap daemon for restart: {error}"))?;
        }
        if self.socket.exists() {
            fs::remove_file(&self.socket)
                .map_err(|error| format!("remove old daemon socket for restart: {error}"))?;
        }
        self.cleanup_directory = false;
        Ok(self.directory.clone())
    }

    fn stderr(&mut self) -> String {
        let mut output = String::new();
        if let Some(mut stderr) = self.child.stderr.take() {
            let _ = stderr.read_to_string(&mut output);
        }
        output.trim().to_owned()
    }
}

fn create_process_directory() -> Result<PathBuf, String> {
    let directory =
        PathBuf::from("/tmp").join(format!("rcp-{}-{}", std::process::id(), process_nonce()));
    fs::create_dir(&directory).map_err(|error| format!("create process fixture root: {error}"))?;
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))
        .map_err(|error| format!("restrict process fixture root: {error}"))?;
    Ok(directory)
}

impl Drop for ProcessDaemon {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        if self.cleanup_directory {
            let _ = fs::remove_dir_all(&self.directory);
        }
    }
}

fn call_process_daemon_start(
    socket: &Path,
    request_id: &str,
    attempt_id: &str,
    idempotency_key: &str,
) -> Result<remuda_wire::V2Response, String> {
    let mut client = UnixStream::connect(socket)
        .map_err(|error| format!("connect mock daemon process: {error}"))?;
    write_control_frame(
        &mut client,
        r#"{"protocol":{"major":2,"minor":0},"request_id":"cf-process-hello","operation":"Hello","body":{"client_name":"remuda-conformance","supported_versions":[{"major":2,"minor":0}]}}"#,
    )?;
    let hello = read_control_frame(&mut client)?;
    if !parse_v2_response(&hello)
        .map_err(|_| "mock daemon process Hello response was invalid")?
        .ok
    {
        return Err("mock daemon process Hello negotiation failed".into());
    }
    let request = format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"{request_id}","operation":"StartSession","body":{{"attempt_id":"{attempt_id}","idempotency_key":"{idempotency_key}","image":{{"reference":"ghcr.io/example/macos","digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}},"required_capabilities":{{"os":"darwin","xcode":"16.4","simulator":"ios-18"}}}}}}"#
    );
    write_control_frame(&mut client, &request)?;
    client
        .shutdown(Shutdown::Write)
        .map_err(|error| format!("finish process daemon request: {error}"))?;
    let response = read_control_frame(&mut client)?;
    parse_v2_response(&response).map_err(|_| "mock daemon process response was invalid".into())
}

fn send_process_daemon_start_without_response(
    socket: &Path,
    request_id: &str,
    attempt_id: &str,
    idempotency_key: &str,
) -> Result<(), String> {
    let mut client = UnixStream::connect(socket)
        .map_err(|error| format!("connect process daemon response-loss request: {error}"))?;
    write_control_frame(
        &mut client,
        r#"{"protocol":{"major":2,"minor":0},"request_id":"cf-process-loss-hello","operation":"Hello","body":{"client_name":"remuda-conformance","supported_versions":[{"major":2,"minor":0}]}}"#,
    )?;
    let hello = read_control_frame(&mut client)?;
    if !parse_v2_response(&hello)
        .map_err(|_| "response-loss Hello response was invalid")?
        .ok
    {
        return Err("response-loss Hello negotiation failed".into());
    }
    let request = format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"{request_id}","operation":"StartSession","body":{{"attempt_id":"{attempt_id}","idempotency_key":"{idempotency_key}","image":{{"reference":"ghcr.io/example/macos","digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}},"required_capabilities":{{"os":"darwin","xcode":"16.4","simulator":"ios-18"}}}}}}"#
    );
    write_control_frame(&mut client, &request)?;
    client
        .shutdown(Shutdown::Write)
        .map_err(|error| format!("finish response-loss request: {error}"))?;
    Ok(())
}

fn call_process_daemon_stop(
    socket: &Path,
    request_id: &str,
    session_id: &str,
) -> Result<remuda_wire::V2Response, String> {
    let mut client = UnixStream::connect(socket)
        .map_err(|error| format!("connect process daemon StopSession: {error}"))?;
    write_control_frame(
        &mut client,
        r#"{"protocol":{"major":2,"minor":0},"request_id":"cf-process-stop-hello","operation":"Hello","body":{"client_name":"remuda-conformance","supported_versions":[{"major":2,"minor":0}]}}"#,
    )?;
    let hello = read_control_frame(&mut client)?;
    if !parse_v2_response(&hello)
        .map_err(|_| "StopSession Hello response was invalid")?
        .ok
    {
        return Err("StopSession Hello negotiation failed".into());
    }
    let request = format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"{request_id}","operation":"StopSession","body":{{"session_id":"{session_id}"}}}}"#
    );
    write_control_frame(&mut client, &request)?;
    client
        .shutdown(Shutdown::Write)
        .map_err(|error| format!("finish StopSession request: {error}"))?;
    let response = read_control_frame(&mut client)?;
    parse_v2_response(&response).map_err(|_| "StopSession process response was invalid".into())
}

fn send_process_daemon_stop_without_response(
    socket: &Path,
    request_id: &str,
    session_id: &str,
) -> Result<(), String> {
    let mut client = UnixStream::connect(socket)
        .map_err(|error| format!("connect process daemon stop-loss request: {error}"))?;
    write_control_frame(
        &mut client,
        r#"{"protocol":{"major":2,"minor":0},"request_id":"cf-process-stop-loss-hello","operation":"Hello","body":{"client_name":"remuda-conformance","supported_versions":[{"major":2,"minor":0}]}}"#,
    )?;
    let hello = read_control_frame(&mut client)?;
    if !parse_v2_response(&hello)
        .map_err(|_| "stop-loss Hello response was invalid")?
        .ok
    {
        return Err("stop-loss Hello negotiation failed".into());
    }
    let request = format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"{request_id}","operation":"StopSession","body":{{"session_id":"{session_id}"}}}}"#
    );
    write_control_frame(&mut client, &request)?;
    client
        .shutdown(Shutdown::Write)
        .map_err(|error| format!("finish stop-loss request: {error}"))?;
    Ok(())
}

fn connect_process_daemon_attach(
    socket: &Path,
    session_id: &str,
    attempt_id: &str,
    token: &str,
) -> Result<UnixStream, String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|error| format!("connect process daemon AttachSession: {error}"))?;
    write_control_frame(
        &mut stream,
        r#"{"protocol":{"major":2,"minor":0},"request_id":"cf-process-attach-hello","operation":"Hello","body":{"client_name":"remuda-conformance","supported_versions":[{"major":2,"minor":0}]}}"#,
    )?;
    let hello = read_control_frame(&mut stream)?;
    if !parse_v2_response(&hello)
        .map_err(|_| "AttachSession Hello response was invalid")?
        .ok
    {
        return Err("AttachSession Hello negotiation failed".into());
    }
    let request = format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"cf-process-attach","operation":"AttachSession","body":{{"session_id":"{session_id}","attempt_id":"{attempt_id}","attach_token":"{token}"}}}}"#
    );
    write_control_frame(&mut stream, &request)?;
    let acknowledgement = read_control_frame(&mut stream)?;
    let acknowledgement = parse_v2_response(&acknowledgement)
        .map_err(|_| "AttachSession acknowledgement was invalid")?;
    if !acknowledgement.ok
        || acknowledgement.error.is_some()
        || response_field(&acknowledgement, "phase") != Some("running")
    {
        return Err("AttachSession acknowledgement was not running".into());
    }
    Ok(stream)
}

fn write_attach_frame(stream: &mut UnixStream, payload: &[u8]) -> Result<(), String> {
    let length = u32::try_from(payload.len()).map_err(|_| "attach payload is too large")?;
    stream
        .write_all(&length.to_be_bytes())
        .and_then(|()| stream.write_all(payload))
        .map_err(|error| format!("write attach frame: {error}"))
}

fn read_attach_frame(stream: &mut UnixStream) -> Result<Vec<u8>, String> {
    let mut prefix = [0_u8; 4];
    stream
        .read_exact(&mut prefix)
        .map_err(|error| format!("read attach frame prefix: {error}"))?;
    let length = u32::from_be_bytes(prefix) as usize;
    if length > remuda_wire::MAX_V2_ATTACH_FRAME_BYTES {
        return Err("attach response frame exceeds the configured limit".into());
    }
    let mut payload = vec![0_u8; length];
    stream
        .read_exact(&mut payload)
        .map_err(|error| format!("read attach frame payload: {error}"))?;
    Ok(payload)
}

fn finish_attach_half_close(mut stream: UnixStream) -> Result<(), String> {
    write_attach_frame(&mut stream, &[])?;
    if !read_attach_frame(&mut stream)?.is_empty() {
        return Err("attach half-close did not return a zero frame".into());
    }
    let mut eof = [0_u8; 1];
    (stream
        .read(&mut eof)
        .map_err(|error| format!("read attach half-close EOF: {error}"))?
        == 0)
        .then_some(())
        .ok_or_else(|| "attach half-close stream did not close".to_owned())
}

fn response_session_id(response: &remuda_wire::V2Response) -> Option<&str> {
    response_field(response, "session_id")
}

fn response_field<'a>(response: &'a remuda_wire::V2Response, field: &str) -> Option<&'a str> {
    response
        .body
        .as_ref()
        .filter(|_| response.ok && response.error.is_none())
        .and_then(|body| body.get(field))
        .and_then(serde_json::Value::as_str)
}

fn read_process_daemon_sessions(socket: &Path) -> Result<String, String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|error| format!("connect process daemon inspection: {error}"))?;
    stream
        .write_all(b"PS\n")
        .and_then(|()| stream.shutdown(Shutdown::Write))
        .map_err(|error| format!("write process daemon inspection: {error}"))?;
    let mut response = String::new();
    stream
        .take(128 * 1024)
        .read_to_string(&mut response)
        .map_err(|error| format!("read process daemon inspection: {error}"))?;
    Ok(response)
}

fn process_nonce() -> String {
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    format!("{:x}-{timestamp:x}", std::process::id())
}

fn call_mock_daemon_start(
    daemon: &Daemon<MockProvider, MemoryStore>,
    request_id: &str,
    attempt_id: &str,
    idempotency_key: &str,
) -> Result<remuda_wire::V2Response, String> {
    let (mut client, server) =
        UnixStream::pair().map_err(|error| format!("create UDS pair: {error}"))?;
    let request = format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"{request_id}","operation":"StartSession","body":{{"attempt_id":"{attempt_id}","idempotency_key":"{idempotency_key}","image":{{"reference":"ghcr.io/example/macos","digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}},"required_capabilities":{{"os":"darwin","xcode":"16.4","simulator":"ios-18"}}}}}}"#
    );
    std::thread::scope(|scope| {
        let server = scope.spawn(|| handle_connection(daemon, server));
        write_control_frame(
            &mut client,
            r#"{"protocol":{"major":2,"minor":0},"request_id":"cf-mock-hello","operation":"Hello","body":{"client_name":"remuda-conformance","supported_versions":[{"major":2,"minor":0}]}}"#,
        )?;
        let hello = read_control_frame(&mut client)?;
        let hello =
            parse_v2_response(&hello).map_err(|_| "mock daemon Hello response was invalid")?;
        if !hello.ok {
            return Err("mock daemon Hello negotiation failed".into());
        }
        write_control_frame(&mut client, &request)?;
        client
            .shutdown(Shutdown::Write)
            .map_err(|error| format!("finish mock daemon request: {error}"))?;
        let response = read_control_frame(&mut client)?;
        server
            .join()
            .map_err(|_| "mock daemon UDS handler panicked")?
            .map_err(|error| format!("mock daemon UDS handler: {error}"))?;
        parse_v2_response(&response).map_err(|_| "mock daemon response was invalid".into())
    })
}

fn write_control_frame(stream: &mut UnixStream, json: &str) -> Result<(), String> {
    let length = u32::try_from(json.len()).map_err(|_| "mock daemon request is too large")?;
    stream
        .write_all(&length.to_be_bytes())
        .and_then(|()| stream.write_all(json.as_bytes()))
        .map_err(|error| format!("write mock daemon frame: {error}"))
}

fn read_control_frame(stream: &mut UnixStream) -> Result<Vec<u8>, String> {
    let mut prefix = [0_u8; 4];
    stream
        .read_exact(&mut prefix)
        .map_err(|error| format!("read mock daemon frame length: {error}"))?;
    let length = remuda_wire::parse_v2_response_length(prefix)
        .map_err(|_| "read mock daemon frame length: invalid response length")?;
    let mut payload = vec![0_u8; length];
    stream
        .read_exact(&mut payload)
        .map_err(|error| format!("read mock daemon frame body: {error}"))?;
    Ok(payload)
}

fn validate_fixture(root: &Path, fixture: &Fixture) -> Result<(), String> {
    let path = fixture_path(root, &fixture.path)
        .ok_or_else(|| format!("fixture {} has an unsafe relative path", fixture.id))?;
    let bytes = fs::read(&path).map_err(|error| format!("read fixture {}: {error}", fixture.id))?;
    let digest = format!("{:x}", Sha256::digest(&bytes));
    if digest != fixture.sha256 {
        return Err(format!("fixture {} checksum mismatch", fixture.id));
    }
    match fixture.kind.as_str() {
        "v2_control_request" => {
            parse_v2_request(&bytes).map_err(|error| {
                format!("fixture {} request parse: {}", fixture.id, error.code())
            })?;
            validate_matching_frame(root, fixture, &bytes)?;
        }
        "v2_control_malformed" => {
            let expected = fixture
                .expected_error
                .as_deref()
                .ok_or_else(|| format!("fixture {} has no expected error", fixture.id))?;
            let actual = parse_v2_request(&bytes)
                .err()
                .map(V2WireError::code)
                .ok_or_else(|| format!("fixture {} unexpectedly parsed", fixture.id))?;
            if actual != expected {
                return Err(format!(
                    "fixture {} returned unexpected request error",
                    fixture.id
                ));
            }
        }
        "v2_control_response" => validate_response_fixture(root, fixture, &bytes)?,
        "v2_hello_response" => validate_hello_response_fixture(root, fixture, &bytes)?,
        "v2_control_operation_error" => {
            let response = parse_v2_response(&bytes)
                .map_err(|_| format!("fixture {} response parse failed", fixture.id))?;
            let error = response
                .error
                .as_ref()
                .filter(|_| !response.ok && response.body.is_none())
                .ok_or_else(|| format!("fixture {} lacks an operation error", fixture.id))?;
            if fixture.expected_operation.as_deref() != Some(error.operation.as_str())
                || fixture.expected_phase.as_deref() != Some(error.phase.as_str())
                || fixture.expected_class.as_deref() != Some(error.class.as_str())
                || fixture.expected_retryable != Some(error.retryable)
                || fixture.expected_code.as_deref() != Some(error.code.as_str())
            {
                return Err(format!(
                    "fixture {} returned unexpected operation error",
                    fixture.id
                ));
            }
        }
        "v2_control_response_mismatch" => {
            let expected_id = fixture
                .expected_request_id
                .as_deref()
                .ok_or_else(|| format!("fixture {} has no expected request ID", fixture.id))?;
            let response = parse_v2_response(&bytes)
                .map_err(|_| format!("fixture {} response parse failed", fixture.id))?;
            let actual = validate_v2_response_request_id(&response, expected_id)
                .err()
                .map(remuda_wire::V2ResponseError::code)
                .ok_or_else(|| format!("fixture {} unexpectedly matched request ID", fixture.id))?;
            if fixture.expected_error.as_deref() != Some(actual) {
                return Err(format!(
                    "fixture {} has unsupported response error",
                    fixture.id
                ));
            }
        }
        "v2_control_response_malformed" => validate_malformed_response_fixture(fixture, &bytes)?,
        "v2_control_response_frame_malformed" => {
            validate_malformed_response_frame_fixture(fixture, &bytes)?;
        }
        "decision_mapping" => validate_decision_mapping(&bytes)
            .map_err(|error| format!("fixture {} decision mapping: {error}", fixture.id))?,
        "l0_decision_scenario" => validate_decision_scenario(&bytes)
            .map_err(|error| format!("fixture {} decision scenario: {error}", fixture.id))?,
        "l1_response_loss_scenario" => validate_response_loss_scenario(&bytes)
            .map_err(|error| format!("fixture {} response-loss scenario: {error}", fixture.id))?,
        "l1_restart_scenario" => validate_restart_scenario(&bytes)
            .map_err(|error| format!("fixture {} restart scenario: {error}", fixture.id))?,
        "l1_stop_loss_scenario" => validate_stop_loss_scenario(&bytes)
            .map_err(|error| format!("fixture {} stop-loss scenario: {error}", fixture.id))?,
        "l1_attach_scenario" => validate_attach_scenario(&bytes)
            .map_err(|error| format!("fixture {} attach scenario: {error}", fixture.id))?,
        "l1_attach_reconnect_scenario" => {
            validate_attach_reconnect_scenario(&bytes).map_err(|error| {
                format!("fixture {} attach-reconnect scenario: {error}", fixture.id)
            })?;
        }
        "l1_attach_rejection_scenario" | "l1_attach_identity_rejection_scenario" => {
            validate_attach_rejection_fixture(fixture, &bytes)?;
        }
        _ => return Err(format!("fixture {} has unsupported kind", fixture.id)),
    }
    Ok(())
}

fn validate_response_fixture(root: &Path, fixture: &Fixture, bytes: &[u8]) -> Result<(), String> {
    parse_v2_response(bytes)
        .map_err(|_| format!("fixture {} response parse failed", fixture.id))?;
    validate_matching_frame(root, fixture, bytes)
}

fn validate_hello_response_fixture(
    root: &Path,
    fixture: &Fixture,
    bytes: &[u8],
) -> Result<(), String> {
    let response = parse_v2_response(bytes)
        .map_err(|_| format!("fixture {} response parse failed", fixture.id))?;
    remuda_wire::parse_v2_hello_response(&response)
        .map_err(|_| format!("fixture {} Hello identity parse failed", fixture.id))?;
    validate_matching_frame(root, fixture, bytes)
}

fn validate_attach_rejection_fixture(fixture: &Fixture, bytes: &[u8]) -> Result<(), String> {
    let result = match fixture.kind.as_str() {
        "l1_attach_rejection_scenario" => validate_attach_rejection_scenario(bytes),
        "l1_attach_identity_rejection_scenario" => {
            validate_attach_identity_rejection_scenario(bytes)
        }
        _ => unreachable!("fixture kind was matched by caller"),
    };
    result.map_err(|error| format!("fixture {} attach rejection scenario: {error}", fixture.id))
}

fn validate_malformed_response_fixture(fixture: &Fixture, bytes: &[u8]) -> Result<(), String> {
    let expected = fixture
        .expected_error
        .as_deref()
        .ok_or_else(|| format!("fixture {} has no expected error", fixture.id))?;
    let actual = parse_v2_response(bytes)
        .err()
        .map(remuda_wire::V2ResponseError::code)
        .ok_or_else(|| format!("fixture {} unexpectedly parsed", fixture.id))?;
    (actual == expected)
        .then_some(())
        .ok_or_else(|| format!("fixture {} returned unexpected response error", fixture.id))
}

fn validate_malformed_response_frame_fixture(
    fixture: &Fixture,
    bytes: &[u8],
) -> Result<(), String> {
    let expected = fixture
        .expected_error
        .as_deref()
        .ok_or_else(|| format!("fixture {} has no expected error", fixture.id))?;
    let frame = std::str::from_utf8(bytes)
        .ok()
        .and_then(|value| decode_hex(value.trim()))
        .ok_or_else(|| format!("fixture {} response frame is not lowercase hex", fixture.id))?;
    let prefix: [u8; 4] = frame
        .as_slice()
        .try_into()
        .map_err(|_| format!("fixture {} response frame is not four bytes", fixture.id))?;
    let actual = remuda_wire::parse_v2_response_length(prefix)
        .err()
        .map(remuda_wire::V2ResponseError::code)
        .ok_or_else(|| format!("fixture {} response frame unexpectedly parsed", fixture.id))?;
    (actual == expected).then_some(()).ok_or_else(|| {
        format!(
            "fixture {} returned unexpected response frame error",
            fixture.id
        )
    })
}

fn validate_matching_frame(root: &Path, fixture: &Fixture, bytes: &[u8]) -> Result<(), String> {
    let Some(frame_path) = fixture.frame_hex_path.as_deref() else {
        return Ok(());
    };
    let path = fixture_path(root, frame_path)
        .ok_or_else(|| format!("fixture {} has an unsafe frame path", fixture.id))?;
    let frame_hex = fs::read_to_string(&path)
        .map_err(|error| format!("read frame for fixture {}: {error}", fixture.id))?;
    let frame = decode_hex(frame_hex.trim())
        .ok_or_else(|| format!("fixture {} frame is not lowercase hex", fixture.id))?;
    let prefix: [u8; 4] = frame
        .get(..4)
        .ok_or_else(|| format!("fixture {} frame is too short", fixture.id))?
        .try_into()
        .map_err(|_| format!("fixture {} frame prefix is invalid", fixture.id))?;
    let length = if fixture.kind.starts_with("v2_control_response") {
        remuda_wire::parse_v2_response_length(prefix)
            .map_err(|_| format!("fixture {} response frame length is invalid", fixture.id))?
    } else {
        parse_v2_request_length(prefix)
            .map_err(|error| format!("fixture {} frame length: {}", fixture.id, error.code()))?
    };
    if length != bytes.len() || frame.get(4..) != Some(bytes) {
        return Err(format!(
            "fixture {} frame does not match JSON bytes",
            fixture.id
        ));
    }
    Ok(())
}

fn fixture_path(root: &Path, relative: &str) -> Option<PathBuf> {
    let path = Path::new(relative);
    (!path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_))))
    .then(|| root.join(path))
}

fn decode_hex(value: &str) -> Option<Vec<u8>> {
    (value.len() % 2 == 0
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()))
    .then(|| {
        value
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| {
                std::str::from_utf8(pair)
                    .ok()
                    .and_then(|pair| u8::from_str_radix(pair, 16).ok())
            })
            .collect()
    })
    .flatten()
}

const EXPECTED_DECISION_MAPPING: [(&str, &str, &str); 7] = [
    ("author_actionable", "surface_correction", "retry_unchanged"),
    ("capacity_busy", "wait_or_requeue", "fallback_provider"),
    (
        "transient_before_side_effects",
        "bounded_identical_retry",
        "new_attempt",
    ),
    (
        "uncertain_after_side_effects",
        "reconcile_exact_attempt",
        "new_start",
    ),
    (
        "terminal_workload_failure",
        "record_terminal_outcome",
        "transparent_replacement",
    ),
    ("stopping", "retry_same_cleanup", "release_capacity"),
    (
        "provider_loss",
        "report_terminal_infrastructure",
        "transparent_replacement",
    ),
];

fn validate_decision_mapping(bytes: &[u8]) -> Result<(), &'static str> {
    let mapping: DecisionMapping = serde_json::from_slice(bytes).map_err(|_| "invalid JSON")?;
    if mapping.schema_version != 1 || mapping.decisions.len() != EXPECTED_DECISION_MAPPING.len() {
        return Err("unexpected schema or decision count");
    }
    if mapping
        .decisions
        .iter()
        .zip(EXPECTED_DECISION_MAPPING)
        .all(|(actual, expected)| {
            (
                actual.class.as_str(),
                actual.required_action.as_str(),
                actual.forbidden_action.as_str(),
            ) == expected
        })
    {
        Ok(())
    } else {
        Err("unexpected decision mapping")
    }
}

fn validate_decision_scenario(bytes: &[u8]) -> Result<(), &'static str> {
    let scenario: DecisionScenario = serde_json::from_slice(bytes).map_err(|_| "invalid JSON")?;
    let expected = EXPECTED_DECISION_MAPPING
        .iter()
        .find(|(class, _, _)| *class == scenario.scenario)
        .ok_or("unsupported decision scenario")?;
    let expected_operation = match scenario.scenario.as_str() {
        "stopping" => "StopSession",
        "provider_loss" => "InspectSessions",
        _ => "StartSession",
    };
    let expected_key = format!("cf-{}-001", scenario.scenario.replace('_', "-"));
    (scenario.schema_version == 1
        && scenario.request.operation == expected_operation
        && scenario.request.idempotency_key == expected_key
        && scenario.outcome.class == expected.0
        && scenario.outcome.required_action == expected.1
        && scenario.outcome.forbidden_action == expected.2
        && scenario.outcome.provider_creates == 0)
        .then_some(())
        .ok_or("unexpected decision scenario")
}

fn validate_response_loss_scenario(bytes: &[u8]) -> Result<(), &'static str> {
    let scenario: ResponseLossScenario =
        serde_json::from_slice(bytes).map_err(|_| "invalid JSON")?;
    (scenario.schema_version == 1
        && scenario.scenario == "start_response_loss"
        && scenario.request.operation == "StartSession"
        && scenario.request.attempt_id == "att-cf-response-loss"
        && scenario.request.idempotency_key == "cf-response-loss-001"
        && scenario.outcome.replay == "same_session"
        && scenario.outcome.new_attempt_forbidden
        && scenario.outcome.provider_creates == 1)
        .then_some(())
        .ok_or("unexpected response-loss scenario")
}

fn validate_restart_scenario(bytes: &[u8]) -> Result<(), &'static str> {
    let scenario: RestartScenario = serde_json::from_slice(bytes).map_err(|_| "invalid JSON")?;
    (scenario.schema_version == 1
        && scenario.scenario == "daemon_restart"
        && scenario.request.operation == "StartSession"
        && scenario.request.attempt_id == "att-cf-daemon-restart"
        && scenario.request.idempotency_key == "cf-daemon-restart-001"
        && scenario.outcome.replay == "same_session"
        && scenario.outcome.duplicate_session_forbidden)
        .then_some(())
        .ok_or("unexpected restart scenario")
}

fn validate_stop_loss_scenario(bytes: &[u8]) -> Result<(), &'static str> {
    let scenario: StopLossScenario = serde_json::from_slice(bytes).map_err(|_| "invalid JSON")?;
    (scenario.schema_version == 1
        && scenario.scenario == "stop_response_loss"
        && scenario.request.operation == "StopSession"
        && scenario.outcome.replay == "destroyed"
        && scenario.outcome.duplicate_cleanup_forbidden)
        .then_some(())
        .ok_or("unexpected stop-loss scenario")
}

fn validate_attach_scenario(bytes: &[u8]) -> Result<(), &'static str> {
    let scenario: AttachScenario = serde_json::from_slice(bytes).map_err(|_| "invalid JSON")?;
    (scenario.schema_version == 1
        && scenario.scenario == "attach_echo"
        && scenario.request.operation == "AttachSession"
        && scenario.request.payload_hex == "62696e617279006563686fff"
        && scenario.outcome.echo == "byte_identical"
        && scenario.outcome.half_close == "zero_frame")
        .then_some(())
        .ok_or("unexpected attach scenario")
}

fn validate_attach_reconnect_scenario(bytes: &[u8]) -> Result<(), &'static str> {
    let scenario: AttachReconnectScenario =
        serde_json::from_slice(bytes).map_err(|_| "invalid JSON")?;
    (scenario.schema_version == 1
        && scenario.scenario == "attach_reconnect"
        && scenario.request.operation == "AttachSession"
        && scenario.outcome.reconnect == "same_session"
        && scenario.outcome.half_close == "zero_frame")
        .then_some(())
        .ok_or("unexpected attach-reconnect scenario")
}

fn validate_attach_rejection_scenario(bytes: &[u8]) -> Result<(), &'static str> {
    let scenario: AttachRejectionScenario =
        serde_json::from_slice(bytes).map_err(|_| "invalid JSON")?;
    (scenario.schema_version == 1
        && scenario.scenario == "attach_wrong_token"
        && scenario.request.operation == "AttachSession"
        && scenario.request.credential == "wrong_token"
        && scenario.outcome.error_code == "attach_rejected"
        && scenario.outcome.workload_bytes == 0)
        .then_some(())
        .ok_or("unexpected attach rejection scenario")
}

fn validate_attach_identity_rejection_scenario(bytes: &[u8]) -> Result<(), &'static str> {
    let scenario: AttachIdentityRejectionScenario =
        serde_json::from_slice(bytes).map_err(|_| "invalid JSON")?;
    (scenario.schema_version == 1
        && scenario.scenario == "attach_wrong_attempt"
        && scenario.request.operation == "AttachSession"
        && scenario.request.identity == "wrong_attempt"
        && scenario.outcome.error_code == "attach_rejected"
        && scenario.outcome.workload_bytes == 0)
        .then_some(())
        .ok_or("unexpected attach identity rejection scenario")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema_version: u16,
    protocol: ManifestProtocol,
    fixtures: Vec<Fixture>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestProtocol {
    major: u16,
    minor: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    id: String,
    kind: String,
    path: String,
    #[serde(default)]
    frame_hex_path: Option<String>,
    #[serde(default)]
    expected_error: Option<String>,
    #[serde(default)]
    expected_request_id: Option<String>,
    #[serde(default)]
    expected_operation: Option<String>,
    #[serde(default)]
    expected_phase: Option<String>,
    #[serde(default)]
    expected_class: Option<String>,
    #[serde(default)]
    expected_retryable: Option<bool>,
    #[serde(default)]
    expected_code: Option<String>,
    sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DecisionMapping {
    schema_version: u16,
    decisions: Vec<Decision>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    class: String,
    required_action: String,
    forbidden_action: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DecisionScenario {
    schema_version: u16,
    scenario: String,
    request: ScenarioRequest,
    outcome: ScenarioOutcome,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScenarioRequest {
    operation: String,
    idempotency_key: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScenarioOutcome {
    class: String,
    required_action: String,
    forbidden_action: String,
    provider_creates: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResponseLossScenario {
    schema_version: u16,
    scenario: String,
    request: ResponseLossRequest,
    outcome: ResponseLossOutcome,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResponseLossRequest {
    operation: String,
    attempt_id: String,
    idempotency_key: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResponseLossOutcome {
    replay: String,
    new_attempt_forbidden: bool,
    provider_creates: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RestartScenario {
    schema_version: u16,
    scenario: String,
    request: ResponseLossRequest,
    outcome: RestartOutcome,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RestartOutcome {
    replay: String,
    duplicate_session_forbidden: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StopLossScenario {
    schema_version: u16,
    scenario: String,
    request: StopLossRequest,
    outcome: StopLossOutcome,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StopLossRequest {
    operation: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StopLossOutcome {
    replay: String,
    duplicate_cleanup_forbidden: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttachScenario {
    schema_version: u16,
    scenario: String,
    request: AttachScenarioRequest,
    outcome: AttachScenarioOutcome,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttachScenarioRequest {
    operation: String,
    payload_hex: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttachScenarioOutcome {
    echo: String,
    half_close: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttachReconnectScenario {
    schema_version: u16,
    scenario: String,
    request: StopLossRequest,
    outcome: AttachReconnectOutcome,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttachReconnectOutcome {
    reconnect: String,
    half_close: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttachRejectionScenario {
    schema_version: u16,
    scenario: String,
    request: AttachRejectionRequest,
    outcome: AttachRejectionOutcome,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttachRejectionRequest {
    operation: String,
    credential: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttachRejectionOutcome {
    error_code: String,
    workload_bytes: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttachIdentityRejectionScenario {
    schema_version: u16,
    scenario: String,
    request: AttachIdentityRejectionRequest,
    outcome: AttachRejectionOutcome,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttachIdentityRejectionRequest {
    operation: String,
    identity: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_only_validates_the_checked_in_public_corpus() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("crate lives under workspace crates directory")
            .join("conformance");
        assert_eq!(
            decode_only(root),
            Ok(DecodeOnlyReport { fixture_count: 26 })
        );
    }

    #[test]
    fn decode_only_rejects_a_manifest_fixture_path_that_escapes_the_corpus_root() {
        let root = std::env::temp_dir().join(format!("remuda-conformance-{}", std::process::id()));
        fs::create_dir(&root).expect("create temporary corpus root");
        fs::write(
            root.join("manifest.json"),
            r#"{"schema_version":1,"protocol":{"major":2,"minor":0},"fixtures":[{"id":"CF-path","kind":"v2_control_request","path":"../outside.json","sha256":"00"}]}"#,
        )
        .expect("write unsafe fixture manifest");

        assert_eq!(
            decode_only(&root),
            Err("fixture CF-path has an unsafe relative path".into())
        );
        fs::remove_dir_all(root).expect("remove temporary corpus root");
    }

    #[test]
    fn decision_scenario_rejects_a_capacity_outcome_that_creates_another_provider() {
        assert_eq!(
            validate_decision_scenario(
                br#"{"schema_version":1,"scenario":"capacity_busy","request":{"operation":"StartSession","idempotency_key":"cf-capacity-busy-001"},"outcome":{"class":"capacity_busy","required_action":"wait_or_requeue","forbidden_action":"fallback_provider","provider_creates":1}}"#,
            ),
            Err("unexpected decision scenario")
        );
    }

    #[test]
    fn response_loss_scenario_rejects_a_new_attempt_decision() {
        assert_eq!(
            validate_response_loss_scenario(
                br#"{"schema_version":1,"scenario":"start_response_loss","request":{"operation":"StartSession","attempt_id":"att-cf-response-loss","idempotency_key":"cf-response-loss-001"},"outcome":{"replay":"same_session","new_attempt_forbidden":false,"provider_creates":1}}"#,
            ),
            Err("unexpected response-loss scenario")
        );
    }

    #[test]
    fn restart_scenario_rejects_a_duplicate_session_outcome() {
        assert_eq!(
            validate_restart_scenario(
                br#"{"schema_version":1,"scenario":"daemon_restart","request":{"operation":"StartSession","attempt_id":"att-cf-daemon-restart","idempotency_key":"cf-daemon-restart-001"},"outcome":{"replay":"same_session","duplicate_session_forbidden":false}}"#,
            ),
            Err("unexpected restart scenario")
        );
    }

    #[test]
    fn stop_loss_scenario_rejects_a_duplicate_cleanup_outcome() {
        assert_eq!(
            validate_stop_loss_scenario(
                br#"{"schema_version":1,"scenario":"stop_response_loss","request":{"operation":"StopSession"},"outcome":{"replay":"destroyed","duplicate_cleanup_forbidden":false}}"#,
            ),
            Err("unexpected stop-loss scenario")
        );
    }

    #[test]
    fn attach_scenario_rejects_a_textual_echo_contract() {
        assert_eq!(
            validate_attach_scenario(
                br#"{"schema_version":1,"scenario":"attach_echo","request":{"operation":"AttachSession","payload_hex":"62696e617279006563686fff"},"outcome":{"echo":"text_normalized","half_close":"zero_frame"}}"#,
            ),
            Err("unexpected attach scenario")
        );
    }

    #[test]
    fn attach_reconnect_scenario_rejects_an_open_ended_half_close() {
        assert_eq!(
            validate_attach_reconnect_scenario(
                br#"{"schema_version":1,"scenario":"attach_reconnect","request":{"operation":"AttachSession"},"outcome":{"reconnect":"same_session","half_close":"open_ended"}}"#,
            ),
            Err("unexpected attach-reconnect scenario")
        );
    }

    #[test]
    fn process_scenario_directory_is_owner_only() {
        let directory = create_process_directory().expect("create process scenario directory");
        assert_eq!(
            fs::metadata(&directory)
                .expect("read process scenario directory metadata")
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        fs::remove_dir_all(directory).expect("remove owned process scenario directory");
    }

    #[test]
    fn process_scenario_socket_path_fits_macos_unix_socket_limit() {
        let directory = create_process_directory().expect("create process scenario directory");
        let socket = directory.join("remudad.sock");
        assert!(
            socket.as_os_str().len() < 104,
            "Darwin sockaddr_un requires a short UDS path: {}",
            socket.display()
        );
        fs::remove_dir_all(directory).expect("remove owned process scenario directory");
    }

    #[test]
    fn mock_daemon_capacity_scenario_keeps_one_provider_resource() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("crate lives under workspace crates directory")
            .join("conformance");
        mock_daemon_capacity_scenario(root).expect("mock daemon capacity scenario passes");
    }

    #[test]
    fn mock_daemon_author_actionable_replay_keeps_one_provider_resource() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("crate lives under workspace crates directory")
            .join("conformance");
        mock_daemon_author_actionable_scenario(root)
            .expect("mock daemon author-actionable scenario passes");
    }
}
