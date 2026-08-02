//! Phase 1, slice 5: v2 Doctor acceptance test.

mod support;

use support::DaemonProcess;

fn doctor() -> Vec<u8> {
    let json = r#"{"protocol":{"major":2,"minor":0},"request_id":"req-doctor","operation":"Doctor","body":{}}"#;
    let length = u32::try_from(json.len()).expect("test JSON fits in a v2 frame");
    let mut framed = Vec::with_capacity(4 + json.len());
    framed.extend_from_slice(&length.to_be_bytes());
    framed.extend_from_slice(json.as_bytes());
    framed
}

#[test]
fn doctor_returns_non_secret_mock_provider_evidence_over_v2() {
    let mut daemon = DaemonProcess::start_mock("p5").expect("mock daemon starts");
    let response = daemon
        .call_v2_after_hello(&doctor())
        .expect("Doctor response");
    let response = String::from_utf8(response).expect("JSON response is UTF-8");

    assert!(response.contains(r#""ok":true"#));
    assert!(response.contains(r#""request_id":"req-doctor""#));
    assert!(response.contains(r#""name":"mock provider""#));
    assert!(response.contains(r#""passed":true"#));
    assert!(response.contains(r#""evidence":"no external resources required""#));
}
