use remuda_wire::{V2Request, V2WireError, parse_v2_request, parse_v2_request_length};
use sha2::{Digest, Sha256};

const MANIFEST: &str = include_str!("../../../conformance/manifest.json");
const HELLO: &str = include_str!("../../../conformance/wire/requests/hello-v2.json");
const HELLO_FRAME_HEX: &str = include_str!("../../../conformance/wire/frames/hello-v2.hex");
const HELLO_UNKNOWN_FIELD: &str =
    include_str!("../../../conformance/wire/malformed/hello-unknown-field.json");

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
        fixture["id"] == "CF-004"
            && fixture["expected_error"] == "malformed_request"
            && fixture["sha256"]
                == "cbbd0af65923bf8dc8da42c251d6307bb8c6e341fd46e176648ad25144b1e220"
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
}
