use remuda_wire::{
    V2Request, V2ResponseError, V2WireError, parse_v2_hello_response, parse_v2_request,
    parse_v2_request_length, parse_v2_response, validate_v2_response_request_id,
};
use sha2::{Digest, Sha256};

const MANIFEST: &str = include_str!("../../../conformance/manifest.json");
const HELLO: &str = include_str!("../../../conformance/wire/requests/hello-v2.json");
const HELLO_FRAME_HEX: &str = include_str!("../../../conformance/wire/frames/hello-v2.hex");
const HELLO_UNKNOWN_FIELD: &str =
    include_str!("../../../conformance/wire/malformed/hello-unknown-field.json");
const HELLO_UNSUPPORTED_VERSION: &str =
    include_str!("../../../conformance/wire/malformed/hello-unsupported-version.json");
const HELLO_OK_RESPONSE: &str =
    include_str!("../../../conformance/wire/responses/hello-ok-v2.json");
const HELLO_OK_RESPONSE_FRAME_HEX: &str =
    include_str!("../../../conformance/wire/frames/hello-ok-v2.hex");
const DOCTOR_CAPACITY_BUSY_RESPONSE: &str =
    include_str!("../../../conformance/wire/responses/doctor-capacity-busy-v2.json");
const HELLO_RESPONSE_REQUEST_ID_MISMATCH: &str =
    include_str!("../../../conformance/wire/malformed/hello-response-request-id-mismatch.json");
const HELLO_RESPONSE_UNKNOWN_FIELD: &str =
    include_str!("../../../conformance/wire/malformed/hello-response-unknown-field.json");
const EMPTY_RESPONSE_FRAME: &str =
    include_str!("../../../conformance/wire/frames/malformed/response-empty.hex");
const OVERSIZE_RESPONSE_FRAME: &str =
    include_str!("../../../conformance/wire/frames/malformed/response-oversize.hex");
const START_SESSION_DECLARED: &str =
    include_str!("../../../conformance/wire/requests/start-session-declared-v2.json");
const START_SESSION_WORKLOAD_UNKNOWN_FIELD: &str =
    include_str!("../../../conformance/wire/malformed/start-session-workload-unknown-field.json");

fn decode_hex(value: &str) -> Vec<u8> {
    let value = value.trim();
    assert_eq!(value.len() % 2, 0, "fixture hex has complete byte pairs");
    value
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair).expect("fixture hex is ASCII");
            u8::from_str_radix(pair, 16).expect("fixture hex is valid")
        })
        .collect()
}

#[test]
fn manifest_pins_the_supported_hello_fixture_hashes() {
    let manifest: serde_json::Value = serde_json::from_str(MANIFEST).expect("valid manifest JSON");
    assert_eq!(manifest["schema_version"], 1);
    assert_eq!(manifest["protocol"]["major"], 2);
    assert_eq!(manifest["protocol"]["minor"], 0);
    let fixtures = manifest["fixtures"].as_array().expect("fixture array");
    assert!(fixtures.iter().any(|fixture| {
        fixture["id"] == "CF-001"
            && fixture["path"] == "wire/requests/hello-v2.json"
            && fixture["sha256"]
                == "b61a24758d81cd4d63217fabe3cd4af1912fc1b47a09a5b48239a014967464af"
    }));
    assert!(fixtures.iter().any(|fixture| {
        fixture["id"] == "CF-004-response" && fixture["expected_error"] == "malformed_response"
    }));
    assert!(fixtures.iter().any(|fixture| {
        fixture["id"] == "CF-002-hello-incompatible"
            && fixture["expected_error"] == "protocol_incompatible"
            && fixture["sha256"]
                == "299e61ec5e9c3bb454b9e1e4d81ceae8888afc15bfc6ab45305498bdc2b7823a"
    }));
    assert!(fixtures.iter().any(|fixture| {
        fixture["id"] == "CF-013-hello-identity"
            && fixture["kind"] == "v2_hello_response"
            && fixture["sha256"]
                == "fa8353c0ae99af0cc3f459f2193c15893f83de5b20cb2cfc144cda4ca4a25ea9"
    }));
    assert!(fixtures.iter().any(|fixture| {
        fixture["id"] == "CF-007"
            && fixture["kind"] == "v2_control_operation_error"
            && fixture["expected_operation"] == "Doctor"
            && fixture["expected_class"] == "capacity_busy"
    }));
    assert!(fixtures.iter().any(|fixture| {
        fixture["id"] == "CF-004"
            && fixture["expected_error"] == "malformed_request"
            && fixture["sha256"]
                == "cbbd0af65923bf8dc8da42c251d6307bb8c6e341fd46e176648ad25144b1e220"
    }));
    assert!(fixtures.iter().any(|fixture| {
        fixture["id"] == "CF-005"
            && fixture["expected_error"] == "request_id_mismatch"
            && fixture["sha256"]
                == "d5028227ba363c38aeb25f5a8816bf069ba13b1c4d68b4e004dcf09d448d2bd4"
    }));
    assert!(fixtures.iter().any(|fixture| {
        fixture["id"] == "CF-001-start-session"
            && fixture["sha256"]
                == "4539c3ae399a653f5c847cc588e101fbce23e4ecc769d605ace94fb98b04d463"
    }));
}

#[test]
fn cf001_hello_fixture_has_a_stable_hash_frame_and_typed_parse() {
    assert_eq!(
        format!("{:x}", Sha256::digest(HELLO.as_bytes())),
        "b61a24758d81cd4d63217fabe3cd4af1912fc1b47a09a5b48239a014967464af"
    );
    let frame = decode_hex(HELLO_FRAME_HEX);
    let prefix: [u8; 4] = frame[..4].try_into().expect("four-byte frame prefix");
    let length = parse_v2_request_length(prefix).expect("fixture frame length is valid");
    assert_eq!(length, HELLO.len());
    assert_eq!(&frame[4..], HELLO.as_bytes());
    assert!(matches!(
        parse_v2_request(&frame[4..]),
        Ok(V2Request::Hello(request))
            if request.request_id == "cf-hello-001"
                && request.client_name == "conformance-fixture"
    ));
}

#[test]
fn cf004_hello_unknown_field_fixture_has_a_stable_hash_and_typed_rejection() {
    assert_eq!(
        format!("{:x}", Sha256::digest(HELLO_UNKNOWN_FIELD.as_bytes())),
        "cbbd0af65923bf8dc8da42c251d6307bb8c6e341fd46e176648ad25144b1e220"
    );
    assert_eq!(
        parse_v2_request(HELLO_UNKNOWN_FIELD.as_bytes()),
        Err(V2WireError::MalformedRequest)
    );
    assert_eq!(
        format!("{:x}", Sha256::digest(HELLO_UNSUPPORTED_VERSION.as_bytes())),
        "299e61ec5e9c3bb454b9e1e4d81ceae8888afc15bfc6ab45305498bdc2b7823a"
    );
    assert_eq!(
        parse_v2_request(HELLO_UNSUPPORTED_VERSION.as_bytes()),
        Err(V2WireError::ProtocolIncompatible)
    );
}

#[test]
fn cf005_response_fixtures_validate_the_exact_request_id_structurally() {
    assert_eq!(
        format!("{:x}", Sha256::digest(HELLO_OK_RESPONSE.as_bytes())),
        "fa8353c0ae99af0cc3f459f2193c15893f83de5b20cb2cfc144cda4ca4a25ea9"
    );
    let response = parse_v2_response(HELLO_OK_RESPONSE.as_bytes()).expect("valid response");
    assert!(response.ok);
    validate_v2_response_request_id(&response, "cf-hello-001").expect("matching request ID");
    let hello = parse_v2_hello_response(&response).expect("typed Hello identity response");
    assert_eq!(hello.build_artifact_digest, "development-unverified");
    assert_eq!(hello.capabilities.len(), 9);
    let response_frame = decode_hex(HELLO_OK_RESPONSE_FRAME_HEX);
    let response_prefix: [u8; 4] = response_frame[..4]
        .try_into()
        .expect("four-byte response frame prefix");
    assert_eq!(
        remuda_wire::parse_v2_response_length(response_prefix),
        Ok(HELLO_OK_RESPONSE.len())
    );
    assert_eq!(&response_frame[4..], HELLO_OK_RESPONSE.as_bytes());

    assert_eq!(
        format!(
            "{:x}",
            Sha256::digest(HELLO_RESPONSE_REQUEST_ID_MISMATCH.as_bytes())
        ),
        "d5028227ba363c38aeb25f5a8816bf069ba13b1c4d68b4e004dcf09d448d2bd4"
    );
    let mismatch = parse_v2_response(HELLO_RESPONSE_REQUEST_ID_MISMATCH.as_bytes())
        .expect("well-formed mismatched response");
    assert_eq!(
        validate_v2_response_request_id(&mismatch, "cf-hello-001"),
        Err(V2ResponseError::RequestIdMismatch)
    );
    assert_eq!(
        V2ResponseError::RequestIdMismatch.code(),
        "request_id_mismatch"
    );
    assert_eq!(
        parse_v2_response(HELLO_RESPONSE_UNKNOWN_FIELD.as_bytes()),
        Err(V2ResponseError::MalformedResponse)
    );
    assert_eq!(
        V2ResponseError::MalformedResponse.code(),
        "malformed_response"
    );
    assert_eq!(
        remuda_wire::parse_v2_response_length(
            decode_hex(EMPTY_RESPONSE_FRAME)[..4]
                .try_into()
                .expect("empty frame prefix")
        ),
        Err(V2ResponseError::InvalidFrameLength)
    );
    assert_eq!(
        remuda_wire::parse_v2_response_length(
            decode_hex(OVERSIZE_RESPONSE_FRAME)[..4]
                .try_into()
                .expect("oversize frame prefix")
        ),
        Err(V2ResponseError::InvalidFrameLength)
    );
}

#[test]
fn cf007_operation_error_fixture_is_typed_without_relying_on_evidence_prose() {
    assert_eq!(
        format!(
            "{:x}",
            Sha256::digest(DOCTOR_CAPACITY_BUSY_RESPONSE.as_bytes())
        ),
        "c41acc9483361f869292d39e903aa953a86301bcf02abfba67b5125c2d691dbb"
    );
    let response = parse_v2_response(DOCTOR_CAPACITY_BUSY_RESPONSE.as_bytes())
        .expect("typed operation error response");
    let error = response.error.expect("error envelope is present");
    assert!(!response.ok);
    assert!(response.body.is_none());
    assert_eq!(error.operation, "Doctor");
    assert_eq!(error.phase, "admission");
    assert_eq!(error.class, "capacity_busy");
    assert!(!error.retryable);
    assert_eq!(error.code, "capacity_busy");
}

#[test]
fn start_session_fixture_preserves_declared_argv_boundaries_and_rejects_unknown_fields() {
    assert_eq!(
        format!("{:x}", Sha256::digest(START_SESSION_DECLARED.as_bytes())),
        "4539c3ae399a653f5c847cc588e101fbce23e4ecc769d605ace94fb98b04d463"
    );
    assert!(matches!(
        parse_v2_request(START_SESSION_DECLARED.as_bytes()),
        Ok(V2Request::StartSession(request))
            if request.request_id == "cf-start-001"
                && request.spec.workload.as_ref().is_some_and(|workload| {
                    workload
                        .argv()
                        .iter()
                        .map(String::as_str)
                        .eq(["/usr/local/bin/remuda-fixture", "--mode=echo"])
                })
    ));
    assert_eq!(
        format!(
            "{:x}",
            Sha256::digest(START_SESSION_WORKLOAD_UNKNOWN_FIELD.as_bytes())
        ),
        "e297da980f9730d27da01cdb71f865fea2443f0f5167bfbca54a9298c1b54efa"
    );
    assert_eq!(
        parse_v2_request(START_SESSION_WORKLOAD_UNKNOWN_FIELD.as_bytes()),
        Err(V2WireError::MalformedRequest)
    );
}
