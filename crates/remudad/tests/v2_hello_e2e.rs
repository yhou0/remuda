//! Phase 1, slice 1: version-negotiation acceptance tests through the daemon UDS.

mod support;

use support::DaemonProcess;

const MAX_CONTROL_REQUEST_BYTES: usize = 64 * 1024;

fn frame(json: &str) -> Vec<u8> {
    let mut framed = Vec::with_capacity(4 + json.len());
    let length = u32::try_from(json.len()).expect("test JSON fits in a v2 frame");
    framed.extend_from_slice(&length.to_be_bytes());
    framed.extend_from_slice(json.as_bytes());
    framed
}

fn hello(protocol_major: u16, body: &str) -> Vec<u8> {
    frame(&format!(
        r#"{{"protocol":{{"major":{protocol_major},"minor":0}},"request_id":"req-phase1","operation":"Hello","body":{body}}}"#
    ))
}

fn assert_empty_v1_session_list(daemon: &mut DaemonProcess) {
    assert_eq!(
        daemon.call_v1("PS\n").expect("inspect v1 baseline state"),
        "OK\tEMPTY\nEND\n",
        "v2 negotiation must not create a session"
    );
}

#[test]
fn hello_negotiates_v2_without_creating_a_session() {
    let mut daemon = DaemonProcess::start_mock("p1").expect("mock daemon starts");
    let response = daemon
        .call_v2(&hello(
            2,
            r#"{"client_name":"phase1-e2e","supported_versions":[{"major":2,"minor":0}]}"#,
        ))
        .expect("v2 hello response");
    let response = String::from_utf8(response).expect("JSON response is UTF-8");

    assert!(response.contains(r#""ok":true"#));
    assert!(response.contains(r#""request_id":"req-phase1""#));
    assert!(response.contains(r#""negotiated_version":{"major":2,"minor":0}"#));
    for operation in [
        "Hello",
        "Doctor",
        "StartSession",
        "AttachSession",
        "InspectSessions",
        "StopSession",
    ] {
        assert!(
            response.contains(&format!(r#""{operation}""#)),
            "Hello must advertise implemented operation {operation}"
        );
    }
    assert_empty_v1_session_list(&mut daemon);
}

#[test]
fn incompatible_major_and_unknown_fields_fail_closed_without_a_session() {
    let mut daemon = DaemonProcess::start_mock("p1").expect("mock daemon starts");

    let incompatible = daemon
        .call_v2(&hello(
            9,
            r#"{"client_name":"phase1-e2e","supported_versions":[{"major":9,"minor":0}]}"#,
        ))
        .expect("v2 incompatibility response");
    let incompatible = String::from_utf8(incompatible).expect("JSON response is UTF-8");
    assert!(incompatible.contains(r#""ok":false"#));
    assert!(incompatible.contains(r#""class":"author_actionable""#));
    assert!(incompatible.contains(r#""code":"protocol_incompatible""#));

    let unknown_field = daemon
        .call_v2(&hello(
            2,
            r#"{"client_name":"phase1-e2e","supported_versions":[{"major":2,"minor":0}],"surprise":true}"#,
        ))
        .expect("unknown-field response");
    let unknown_field = String::from_utf8(unknown_field).expect("JSON response is UTF-8");
    assert!(unknown_field.contains(r#""ok":false"#));
    assert!(unknown_field.contains(r#""code":"malformed_request""#));

    let unknown_envelope_field = daemon
        .call_v2(&frame(
            r#"{"protocol":{"major":2,"minor":0},"request_id":"req-phase1","operation":"Hello","body":{"client_name":"phase1-e2e","supported_versions":[{"major":2,"minor":0}]},"surprise":true}"#,
        ))
        .expect("unknown-envelope-field response");
    let unknown_envelope_field =
        String::from_utf8(unknown_envelope_field).expect("JSON response is UTF-8");
    assert!(unknown_envelope_field.contains(r#""ok":false"#));
    assert!(unknown_envelope_field.contains(r#""code":"malformed_request""#));
    assert_empty_v1_session_list(&mut daemon);
}

#[test]
fn oversized_v2_frame_is_rejected_before_json_parsing_or_session_creation() {
    let mut daemon = DaemonProcess::start_mock("p1").expect("mock daemon starts");
    let oversized_length =
        u32::try_from(MAX_CONTROL_REQUEST_BYTES + 1).expect("test oversized length fits in a u32");
    let response = daemon
        .call_v2(&oversized_length.to_be_bytes())
        .expect("oversized-frame response");
    let response = String::from_utf8(response).expect("JSON response is UTF-8");

    assert!(response.contains(r#""ok":false"#));
    assert!(response.contains(r#""code":"frame_too_large""#));
    assert_empty_v1_session_list(&mut daemon);
}
