//! Phase 1, slice 4: durable session inspection through the public v2 boundary.

mod support;

use support::DaemonProcess;

fn frame(json: &str) -> Vec<u8> {
    let length = u32::try_from(json.len()).expect("test JSON fits in a v2 frame");
    let mut framed = Vec::with_capacity(4 + json.len());
    framed.extend_from_slice(&length.to_be_bytes());
    framed.extend_from_slice(json.as_bytes());
    framed
}

fn start_session() -> Vec<u8> {
    frame(
        r#"{"protocol":{"major":2,"minor":0},"request_id":"req-start-inspect","operation":"StartSession","body":{"attempt_id":"att-inspect","idempotency_key":"idem-inspect","image":{"reference":"ghcr.io/example/macos","digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"required_capabilities":{"os":"darwin","xcode":"16.4","simulator":"ios-18"}}}"#,
    )
}

fn inspect_sessions(request_id: &str) -> Vec<u8> {
    frame(&format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"{request_id}","operation":"InspectSessions","body":{{}}}}"#
    ))
}

fn session_id(response: &str) -> &str {
    response
        .split(r#""session_id":""#)
        .nth(1)
        .and_then(|tail| tail.split('"').next())
        .expect("StartSession response contains a session ID")
}

#[test]
fn inspect_sessions_reports_the_durable_booting_record() {
    let mut daemon = DaemonProcess::start_mock("p4").expect("mock daemon starts");
    let started = daemon
        .call_v2_after_hello(&start_session())
        .expect("StartSession response");
    let started = String::from_utf8(started).expect("JSON response is UTF-8");
    let session_id = session_id(&started).to_owned();

    let inspected = daemon
        .call_v2_after_hello(&inspect_sessions("req-inspect"))
        .expect("InspectSessions response");
    let inspected = String::from_utf8(inspected).expect("JSON response is UTF-8");

    assert!(inspected.contains(r#""ok":true"#));
    assert!(inspected.contains(r#""session_id":""#));
    assert!(inspected.contains(&session_id));
    assert!(inspected.contains(r#""attempt_id":"att-inspect""#));
    assert!(inspected.contains(r#""phase":"booting""#));
}
