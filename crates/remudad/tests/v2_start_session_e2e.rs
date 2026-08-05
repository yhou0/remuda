//! Phase 1, slice 2: immutable attempt and idempotent `StartSession` acceptance tests.

mod support;

use support::{DaemonProcess, HarnessDirectory};

fn frame(json: &str) -> Vec<u8> {
    let length = u32::try_from(json.len()).expect("test JSON fits in a v2 frame");
    let mut framed = Vec::with_capacity(4 + json.len());
    framed.extend_from_slice(&length.to_be_bytes());
    framed.extend_from_slice(json.as_bytes());
    framed
}

fn start_session(request_id: &str, attempt_id: &str, idempotency_key: &str) -> Vec<u8> {
    frame(&format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"{request_id}","operation":"StartSession","body":{{"attempt_id":"{attempt_id}","idempotency_key":"{idempotency_key}","image":{{"reference":"ghcr.io/example/macos","digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}},"required_capabilities":{{"os":"darwin","xcode":"16.4","simulator":"ios-18"}}}}}}"#
    ))
}

fn stop_session(request_id: &str, session_id: &str) -> Vec<u8> {
    frame(&format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"{request_id}","operation":"StopSession","body":{{"session_id":"{session_id}"}}}}"#
    ))
}

fn start_session_with_workspace(
    request_id: &str,
    attempt_id: &str,
    idempotency_key: &str,
    host_root: &str,
) -> Vec<u8> {
    frame(&format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"{request_id}","operation":"StartSession","body":{{"attempt_id":"{attempt_id}","idempotency_key":"{idempotency_key}","image":{{"reference":"ghcr.io/example/macos","digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}},"required_capabilities":{{"os":"darwin","xcode":"16.4","simulator":"ios-18"}},"workspace":{{"mode":"host_mounted","host_root":"{host_root}"}}}}}}"#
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
fn same_idempotency_key_returns_the_original_attempt_without_new_session() {
    let mut daemon = DaemonProcess::start_mock("p2").expect("mock daemon starts");
    let first = daemon
        .call_v2_after_hello(&start_session("req-first", "att-phase1-a", "idem-phase1"))
        .expect("first StartSession response");
    let first = String::from_utf8(first).expect("JSON response is UTF-8");
    assert!(first.contains(r#""ok":true"#));
    let first_id = session_id(&first).to_owned();

    let replay = daemon
        .call_v2_after_hello(&start_session("req-replay", "att-phase1-a", "idem-phase1"))
        .expect("idempotent replay response");
    let replay = String::from_utf8(replay).expect("JSON response is UTF-8");
    assert!(replay.contains(r#""ok":true"#));
    assert_eq!(session_id(&replay), first_id);

    let conflict = daemon
        .call_v2_after_hello(&start_session(
            "req-conflict",
            "att-phase1-b",
            "idem-phase1",
        ))
        .expect("idempotency conflict response");
    let conflict = String::from_utf8(conflict).expect("JSON response is UTF-8");
    assert!(conflict.contains(r#""ok":false"#));
    assert!(conflict.contains(r#""class":"author_actionable""#));
    assert!(conflict.contains(r#""code":"idempotency_conflict""#));

    let sessions = daemon.call_v1("PS\n").expect("inspect sessions");
    assert_eq!(sessions.matches("OK\tSESSION").count(), 1);
    assert!(sessions.contains(&first_id));

    let stopped = daemon
        .call_v2_after_hello(&stop_session("req-capacity-stop", &first_id))
        .expect("StopSession response");
    let stopped = String::from_utf8(stopped).expect("StopSession response JSON");
    assert!(stopped.contains(r#""ok":true"#));
    assert!(stopped.contains(r#""phase":"destroyed""#));

    let reused = daemon
        .call_v2_after_hello(&start_session(
            "req-capacity-reused",
            "att-capacity-reused",
            "idem-capacity-reused",
        ))
        .expect("reused-capacity StartSession response");
    let reused = String::from_utf8(reused).expect("reused-capacity response JSON");
    assert!(reused.contains(r#""ok":true"#));
    assert_ne!(session_id(&reused), first_id);
}

#[test]
fn public_daemon_reports_capacity_busy_without_creating_a_second_session() {
    let mut daemon = DaemonProcess::start_mock_with_max_sessions("p2-capacity", 1)
        .expect("single-slot mock daemon starts");
    let first = daemon
        .call_v2_after_hello(&start_session(
            "req-capacity-first",
            "att-capacity-first",
            "idem-capacity-first",
        ))
        .expect("first StartSession response");
    let first = String::from_utf8(first).expect("first response JSON");
    assert!(first.contains(r#""ok":true"#));
    let first_id = session_id(&first).to_owned();

    let second = daemon
        .call_v2_after_hello(&start_session(
            "req-capacity-second",
            "att-capacity-second",
            "idem-capacity-second",
        ))
        .expect("capacity response");
    let second = String::from_utf8(second).expect("capacity response JSON");
    assert!(second.contains(r#""ok":false"#));
    assert!(second.contains(r#""class":"capacity_busy""#));
    assert!(second.contains(r#""evidence":"host-local session capacity is exhausted""#));

    let sessions = daemon.call_v1("PS\n").expect("inspect sessions");
    assert_eq!(sessions.matches("OK\tSESSION").count(), 1);
    assert!(sessions.contains(&first_id));
}

#[test]
fn idempotent_replay_after_daemon_restart_reuses_the_durable_attempt() {
    let state = HarnessDirectory::new("s2").expect("durable state directory");
    let first_id = {
        let mut daemon =
            DaemonProcess::start_mock_with_state("p2", &state.path).expect("mock daemon starts");
        let response = daemon
            .call_v2_after_hello(&start_session(
                "req-before-restart",
                "att-phase1-restart",
                "idem-phase1-restart",
            ))
            .expect("first StartSession response");
        let response = String::from_utf8(response).expect("JSON response is UTF-8");
        session_id(&response).to_owned()
    };

    let mut restarted =
        DaemonProcess::start_mock_with_state("p2", &state.path).expect("mock daemon restarts");
    let replay = restarted
        .call_v2_after_hello(&start_session(
            "req-after-restart",
            "att-phase1-restart",
            "idem-phase1-restart",
        ))
        .expect("replay response after restart");
    let replay = String::from_utf8(replay).expect("JSON response is UTF-8");
    assert!(replay.contains(r#""ok":true"#));
    assert_eq!(session_id(&replay), first_id);

    let sessions = restarted.call_v1("PS\n").expect("inspect durable sessions");
    assert_eq!(sessions.matches("OK\tSESSION").count(), 1);
    assert!(sessions.contains(&first_id));
}

#[test]
fn reusing_an_idempotency_key_with_a_different_workspace_root_fails_closed() {
    let first_root_directory =
        HarnessDirectory::new("workspace-fingerprint-a").expect("first root");
    let second_root_directory =
        HarnessDirectory::new("workspace-fingerprint-b").expect("second root");
    let first_root = first_root_directory
        .path
        .to_str()
        .expect("UTF-8 first root");
    let second_root = second_root_directory
        .path
        .to_str()
        .expect("UTF-8 second root");
    let mut daemon = DaemonProcess::start_mock("workspace-fingerprint").expect("mock daemon");

    let first = daemon
        .call_v2_after_hello(&start_session_with_workspace(
            "req-workspace-first",
            "att-workspace-fingerprint",
            "idem-workspace-fingerprint",
            first_root,
        ))
        .expect("first StartSession response");
    assert!(
        String::from_utf8(first)
            .expect("first response JSON")
            .contains(r#""ok":true"#)
    );

    let conflict = daemon
        .call_v2_after_hello(&start_session_with_workspace(
            "req-workspace-conflict",
            "att-workspace-fingerprint",
            "idem-workspace-fingerprint",
            second_root,
        ))
        .expect("workspace conflict response");
    let conflict = String::from_utf8(conflict).expect("workspace conflict JSON");
    assert!(conflict.contains(r#""ok":false"#));
    assert!(conflict.contains(r#""code":"idempotency_conflict""#));
}
