//! Bootstrap-secret delivery and redaction acceptance tests through the public daemon socket.

mod support;

use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use support::{DaemonProcess, HarnessDirectory, read_v2_frame, write_v2_frame};

const SECRET_MARKER: &str = "seeded-bootstrap-marker-must-never-escape";

fn frame(json: &str) -> Vec<u8> {
    let length = u32::try_from(json.len()).expect("test JSON fits in a v2 frame");
    let mut framed = Vec::with_capacity(4 + json.len());
    framed.extend_from_slice(&length.to_be_bytes());
    framed.extend_from_slice(json.as_bytes());
    framed
}

fn epoch_millis_after(duration: Duration) -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock after epoch")
        .as_millis()
        .saturating_add(duration.as_millis())
        .try_into()
        .expect("test expiry fits in u64")
}

fn start_session(expires_at_epoch_ms: u64) -> Vec<u8> {
    start_session_to("/private/remuda/bootstrap", expires_at_epoch_ms)
}

fn start_session_to(guest_path: &str, expires_at_epoch_ms: u64) -> Vec<u8> {
    frame(&format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"req-bootstrap-start","operation":"StartSession","body":{{"attempt_id":"att-bootstrap-e2e","idempotency_key":"idem-bootstrap-e2e","image":{{"reference":"ghcr.io/example/macos","digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}},"required_capabilities":{{"os":"darwin","xcode":"16.4","simulator":"ios-18"}},"bootstrap":{{"id":"bootstrap-e2e","expires_at_epoch_ms":{expires_at_epoch_ms},"guest_path":"{guest_path}","bytes":"c2VlZGVkLWJvb3RzdHJhcC1tYXJrZXItbXVzdC1uZXZlci1lc2NhcGU="}}}}}}"#
    ))
}

fn json_field<'a>(response: &'a str, field: &str) -> &'a str {
    response
        .split(&format!("\"{field}\":\""))
        .nth(1)
        .and_then(|tail| tail.split('"').next())
        .unwrap_or_else(|| panic!("response must contain {field}"))
}

fn attach_request(session_id: &str, attempt_id: &str, attach_token: &str) -> String {
    format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"req-bootstrap-attach","operation":"AttachSession","body":{{"session_id":"{session_id}","attempt_id":"{attempt_id}","attach_token":"{attach_token}"}}}}"#
    )
}

fn finish_attach_input(stream: &mut UnixStream) {
    stream
        .write_all(&0_u32.to_be_bytes())
        .expect("write attach input EOF");
}

fn read_attach_frame(stream: &mut UnixStream) -> Vec<u8> {
    let mut prefix = [0_u8; 4];
    stream
        .read_exact(&mut prefix)
        .expect("read attach frame prefix");
    let length = u32::from_be_bytes(prefix) as usize;
    let mut payload = vec![0_u8; length];
    stream
        .read_exact(&mut payload)
        .expect("read attach frame payload");
    payload
}

fn assert_marker_absent(path: &std::path::Path) {
    let contents = fs::read_to_string(path).expect("read private durable store");
    assert!(
        !contents.contains(SECRET_MARKER),
        "bootstrap bytes must never enter the durable store"
    );
}

#[test]
fn bootstrap_payload_is_redacted_delivered_once_and_removed_on_stop() {
    let state = HarnessDirectory::new("p5-bootstrap").expect("state directory");
    let state_dir = state.path.join("state");
    let mut daemon =
        DaemonProcess::start_mock_with_state("p5-bootstrap", &state_dir).expect("mock daemon");

    let started = String::from_utf8(
        daemon
            .call_v2_after_hello(&start_session(epoch_millis_after(Duration::from_secs(60))))
            .expect("StartSession response"),
    )
    .expect("StartSession JSON");
    assert!(started.contains(r#""ok":true"#));
    assert!(!started.contains(SECRET_MARKER));
    assert_marker_absent(&state_dir.join("sessions.v6"));
    let session_id = json_field(&started, "session_id");
    let attempt_id = json_field(&started, "attempt_id");
    let attach_token = json_field(&started, "attach_token");

    let pending = String::from_utf8(
        daemon
            .call_v2_after_hello(&frame(
                r#"{"protocol":{"major":2,"minor":0},"request_id":"req-bootstrap-inspect-pending","operation":"InspectSessions","body":{}}"#,
            ))
            .expect("InspectSessions response"),
    )
    .expect("InspectSessions JSON");
    assert!(pending.contains(r#""delivery_status":"pending"#));
    assert!(pending.contains(r#""guest_path":"/private/remuda/bootstrap"#));
    assert!(!pending.contains(SECRET_MARKER));

    let mut stream = daemon
        .connect_v2_after_hello()
        .expect("negotiate AttachSession connection");
    write_v2_frame(
        &mut stream,
        &attach_request(session_id, attempt_id, attach_token),
    )
    .expect("write AttachSession");
    let acknowledgement = String::from_utf8(read_v2_frame(&mut stream).expect("AttachSession ack"))
        .expect("AttachSession ack JSON");
    assert!(acknowledgement.contains(r#""ok":true"#));
    assert!(!acknowledgement.contains(SECRET_MARKER));
    finish_attach_input(&mut stream);
    assert!(read_attach_frame(&mut stream).is_empty());

    let delivered = String::from_utf8(
        daemon
            .call_v2_after_hello(&frame(
                r#"{"protocol":{"major":2,"minor":0},"request_id":"req-bootstrap-inspect-delivered","operation":"InspectSessions","body":{}}"#,
            ))
            .expect("InspectSessions response"),
    )
    .expect("InspectSessions JSON");
    assert!(delivered.contains(r#""delivery_status":"delivered"#));
    assert!(!delivered.contains(SECRET_MARKER));
    assert_marker_absent(&state_dir.join("sessions.v6"));

    let stopped = String::from_utf8(
        daemon
            .call_v2_after_hello(&frame(&format!(
                r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"req-bootstrap-stop","operation":"StopSession","body":{{"session_id":"{session_id}"}}}}"#
            )))
            .expect("StopSession response"),
    )
    .expect("StopSession JSON");
    assert!(stopped.contains(r#""phase":"destroyed"#));
    assert!(!stopped.contains(SECRET_MARKER));

    let removed = String::from_utf8(
        daemon
            .call_v2_after_hello(&frame(
                r#"{"protocol":{"major":2,"minor":0},"request_id":"req-bootstrap-inspect-removed","operation":"InspectSessions","body":{}}"#,
            ))
            .expect("InspectSessions response"),
    )
    .expect("InspectSessions JSON");
    assert!(removed.contains(r#""delivery_status":"removed"#));
    assert!(!removed.contains(SECRET_MARKER));
    assert_marker_absent(&state_dir.join("sessions.v6"));
}

#[test]
fn expired_bootstrap_is_rejected_before_any_session_or_provider_side_effect() {
    let state = HarnessDirectory::new("p5-bootstrap-expired").expect("state directory");
    let state_dir = state.path.join("state");
    let mut daemon = DaemonProcess::start_mock_with_state("p5-bootstrap-expired", &state_dir)
        .expect("mock daemon");

    let expired = String::from_utf8(
        daemon
            .call_v2_after_hello(&start_session(1))
            .expect("expired StartSession response"),
    )
    .expect("expired StartSession JSON");
    assert!(expired.contains(r#""ok":false"#));
    assert!(expired.contains(r#""code":"bootstrap_expired"#));
    assert!(!expired.contains(SECRET_MARKER));
    let sessions = daemon.call_v1("PS\n").expect("inspect rejected admission");
    assert!(!sessions.contains("SESSION"), "{sessions}");
    assert!(!state_dir.join("sessions.v6").exists());
}

#[test]
fn bootstrap_target_inside_the_provider_workspace_is_rejected_before_private_delivery() {
    let state = HarnessDirectory::new("p5-bootstrap-workspace").expect("state directory");
    let state_dir = state.path.join("state");
    let mut daemon = DaemonProcess::start_mock_with_state("p5-bootstrap-workspace", &state_dir)
        .expect("mock daemon");
    let started = String::from_utf8(
        daemon
            .call_v2_after_hello(&start_session_to(
                "/workspace/bootstrap",
                epoch_millis_after(Duration::from_secs(60)),
            ))
            .expect("StartSession response"),
    )
    .expect("StartSession JSON");
    let session_id = json_field(&started, "session_id");
    let attempt_id = json_field(&started, "attempt_id");
    let attach_token = json_field(&started, "attach_token");

    let mut stream = daemon
        .connect_v2_after_hello()
        .expect("negotiate AttachSession connection");
    write_v2_frame(
        &mut stream,
        &attach_request(session_id, attempt_id, attach_token),
    )
    .expect("write AttachSession");
    let rejected = String::from_utf8(read_v2_frame(&mut stream).expect("AttachSession rejection"))
        .expect("AttachSession rejection JSON");
    assert!(rejected.contains(r#""ok":false"#));
    assert!(rejected.contains("overlaps the provider guest workspace"));
    assert!(!rejected.contains(SECRET_MARKER));

    let sessions = daemon.call_v1("PS\n").expect("inspect rejected attachment");
    assert!(sessions.contains("\tdestroyed\t"), "{sessions}");
    assert_marker_absent(&state_dir.join("sessions.v6"));
}
