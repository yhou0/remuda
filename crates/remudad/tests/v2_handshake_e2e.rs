//! Phase 1, slice 6: Hello-first v2 transport acceptance test.

mod support;

use support::DaemonProcess;

fn direct_start_session() -> Vec<u8> {
    let json = r#"{"protocol":{"major":2,"minor":0},"request_id":"req-direct-start","operation":"StartSession","body":{"attempt_id":"att-direct","idempotency_key":"idem-direct","image":{"reference":"ghcr.io/example/macos","digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"required_capabilities":{"os":"darwin","xcode":"16.4","simulator":"ios-18"}}}"#;
    frame(json)
}

fn malformed_start_session() -> Vec<u8> {
    frame(
        r#"{"protocol":{"major":2,"minor":0},"request_id":"req-malformed-start","operation":"StartSession","body":{"unexpected":true}}"#,
    )
}

fn over_nested_doctor() -> Vec<u8> {
    let nested_body = (0..32).fold("{}".into(), |body, _| format!(r#"{{"layer":{body}}}"#));
    frame(&format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"req-nested-doctor","operation":"Doctor","body":{nested_body}}}"#
    ))
}

fn frame(json: &str) -> Vec<u8> {
    let length = u32::try_from(json.len()).expect("test JSON fits in a v2 frame");
    let mut framed = Vec::with_capacity(4 + json.len());
    framed.extend_from_slice(&length.to_be_bytes());
    framed.extend_from_slice(json.as_bytes());
    framed
}

#[test]
fn a_v2_operation_requires_hello_before_it_can_create_a_session() {
    let mut daemon = DaemonProcess::start_mock("p6").expect("mock daemon starts");
    let response = daemon
        .call_v2(&direct_start_session())
        .expect("direct operation receives a v2 error");
    let response = String::from_utf8(response).expect("JSON response is UTF-8");

    assert!(response.contains(r#""ok":false"#));
    assert!(response.contains(r#""code":"hello_required""#));
    assert_eq!(
        daemon.call_v1("PS\n").expect("inspect v1 state"),
        "OK\tEMPTY\nEND\n"
    );
}

#[test]
fn malformed_operation_after_hello_reports_its_operation_name() {
    let mut daemon = DaemonProcess::start_mock("p6").expect("mock daemon starts");
    let response = daemon
        .call_v2_after_hello(&malformed_start_session())
        .expect("malformed operation receives a v2 error");
    let response = String::from_utf8(response).expect("JSON response is UTF-8");

    assert!(response.contains(r#""ok":false"#));
    assert!(response.contains(r#""operation":"StartSession""#));
    assert!(response.contains(r#""code":"malformed_request""#));
    assert_eq!(
        daemon.call_v1("PS\n").expect("inspect v1 state"),
        "OK\tEMPTY\nEND\n"
    );
}

#[test]
fn over_nested_operation_after_hello_is_rejected_without_a_session() {
    let mut daemon = DaemonProcess::start_mock("p6").expect("mock daemon starts");
    let response = daemon
        .call_v2_after_hello(&over_nested_doctor())
        .expect("over-nested operation receives a v2 error");
    let response = String::from_utf8(response).expect("JSON response is UTF-8");

    assert!(response.contains(r#""ok":false"#));
    assert!(response.contains(r#""operation":"Doctor""#));
    assert!(response.contains(r#""code":"json_nesting_too_deep""#));
    assert_eq!(
        daemon.call_v1("PS\n").expect("inspect v1 state"),
        "OK\tEMPTY\nEND\n"
    );
}
