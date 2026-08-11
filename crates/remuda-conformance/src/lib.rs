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
use std::os::unix::net::UnixStream;
use std::path::{Component, Path, PathBuf};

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
        "v2_control_response" => {
            parse_v2_response(&bytes)
                .map_err(|_| format!("fixture {} response parse failed", fixture.id))?;
            validate_matching_frame(root, fixture, &bytes)?;
        }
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
        "v2_control_response_malformed" => {
            let expected = fixture
                .expected_error
                .as_deref()
                .ok_or_else(|| format!("fixture {} has no expected error", fixture.id))?;
            let actual = parse_v2_response(&bytes)
                .err()
                .map(remuda_wire::V2ResponseError::code)
                .ok_or_else(|| format!("fixture {} unexpectedly parsed", fixture.id))?;
            if actual != expected {
                return Err(format!(
                    "fixture {} returned unexpected response error",
                    fixture.id
                ));
            }
        }
        "decision_mapping" => validate_decision_mapping(&bytes)
            .map_err(|error| format!("fixture {} decision mapping: {error}", fixture.id))?,
        "l0_decision_scenario" => validate_decision_scenario(&bytes)
            .map_err(|error| format!("fixture {} decision scenario: {error}", fixture.id))?,
        _ => return Err(format!("fixture {} has unsupported kind", fixture.id)),
    }
    Ok(())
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
            Ok(DecodeOnlyReport { fixture_count: 16 })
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
