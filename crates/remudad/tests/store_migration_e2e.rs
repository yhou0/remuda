//! Real daemon coverage for v1 durable-store migration and terminal stop semantics.

mod support;

use remuda_core::SessionId;
use std::fs;
use support::{DaemonProcess, HarnessDirectory};

fn frame(json: &str) -> Vec<u8> {
    let length = u32::try_from(json.len()).expect("test JSON fits in a v2 frame");
    let mut framed = Vec::with_capacity(4 + json.len());
    framed.extend_from_slice(&length.to_be_bytes());
    framed.extend_from_slice(json.as_bytes());
    framed
}

#[test]
fn daemon_migrates_a_v1_record_then_exposes_its_reconciled_terminal_stop() {
    let state = HarnessDirectory::new("legacy-store-e2e").expect("state directory");
    let id = SessionId::new();
    fs::write(
        state.path.join("sessions.v1"),
        format!("{id}\trunning\t-\t-\t6c65676163792d636175736174696f6e\n"),
    )
    .expect("write v1 fixture");

    let mut daemon =
        DaemonProcess::start_mock_with_state("legacy-store-e2e", &state.path).expect("daemon");

    let inspected = daemon.call_v1("PS\n").expect("inspect migrated record");
    assert!(inspected.contains("OK\tSESSION"));
    assert!(inspected.contains(id.as_str()));
    assert!(inspected.contains("failed"));
    assert!(state.path.join("sessions.v1").exists());
    assert!(state.path.join("sessions.v5").exists());

    let stopped = daemon
        .call_v2_after_hello(&frame(&format!(
            r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"req-legacy-stop","operation":"StopSession","body":{{"session_id":"{id}"}}}}"#
        )))
        .expect("stop terminal migrated record");
    let stopped = String::from_utf8(stopped).expect("StopSession JSON response");
    assert!(stopped.contains(r#""ok":true"#));
    assert!(stopped.contains(r#""phase":"failed""#));
}
