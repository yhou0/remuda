//! Decode-only validation for the public, language-neutral Remuda conformance corpus.

#![forbid(unsafe_code)]

use remuda_wire::{
    V2WireError, parse_v2_request, parse_v2_request_length, parse_v2_response,
    validate_v2_response_request_id,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs;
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
            if validate_v2_response_request_id(&response, expected_id).is_ok() {
                return Err(format!(
                    "fixture {} unexpectedly matched request ID",
                    fixture.id
                ));
            }
            if fixture.expected_error.as_deref() != Some("request_id_mismatch") {
                return Err(format!(
                    "fixture {} has unsupported response error",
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
    let length = parse_v2_request_length(prefix)
        .map_err(|error| format!("fixture {} frame length: {}", fixture.id, error.code()))?;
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
            Ok(DecodeOnlyReport { fixture_count: 15 })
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
}
