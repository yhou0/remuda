//! Phase 1, slice 3: pre-attach lifecycle and `StopSession` acceptance tests.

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
        r#"{"protocol":{"major":2,"minor":0},"request_id":"req-start","operation":"StartSession","body":{"attempt_id":"att-lifecycle","idempotency_key":"idem-lifecycle","image":{"reference":"ghcr.io/example/macos","digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"required_capabilities":{"os":"darwin","xcode":"16.4","simulator":"ios-18"}}}"#,
    )
}

fn stop_session(request_id: &str, session_id: &str) -> Vec<u8> {
    frame(&format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"{request_id}","operation":"StopSession","body":{{"session_id":"{session_id}"}}}}"#
    ))
}

fn session_id(response: &str) -> &str {
    response
        .split(r#""session_id":""#)
        .nth(1)
        .and_then(|tail| tail.split('"').next())
        .expect("response contains a session ID")
}

#[test]
fn start_stops_at_booting_until_a_future_attach_proves_readiness() {
    let mut daemon = DaemonProcess::start_mock("p3").expect("mock daemon starts");
    let started = daemon
        .call_v2_after_hello(&start_session())
        .expect("StartSession response");
    let started = String::from_utf8(started).expect("JSON response is UTF-8");

    assert!(started.contains(r#""ok":true"#));
    assert!(started.contains(r#""phase":"booting""#));
    assert!(!started.contains(r#""phase":"running""#));

    let session_id = session_id(&started).to_owned();
    let stopped = daemon
        .call_v2_after_hello(&stop_session("req-stop", &session_id))
        .expect("StopSession response");
    let stopped = String::from_utf8(stopped).expect("JSON response is UTF-8");
    assert!(stopped.contains(r#""ok":true"#));
    assert!(stopped.contains(r#""phase":"destroyed""#));

    let retried = daemon
        .call_v2_after_hello(&stop_session("req-stop-retry", &session_id))
        .expect("repeated StopSession response");
    let retried = String::from_utf8(retried).expect("JSON response is UTF-8");
    assert!(retried.contains(r#""ok":true"#));
    assert!(retried.contains(r#""phase":"destroyed""#));
}
