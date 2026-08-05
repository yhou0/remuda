//! Authenticated mock workload-transport acceptance tests through the public daemon socket.

mod support;

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use support::{DaemonProcess, read_v2_frame, write_v2_frame};

fn start_session() -> Vec<u8> {
    frame(
        r#"{"protocol":{"major":2,"minor":0},"request_id":"req-attach-start","operation":"StartSession","body":{"attempt_id":"att-attach-e2e","idempotency_key":"idem-attach-e2e","image":{"reference":"ghcr.io/example/macos","digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"required_capabilities":{"os":"darwin","xcode":"16.4","simulator":"ios-18"}}}"#,
    )
}

fn frame(json: &str) -> Vec<u8> {
    let length = u32::try_from(json.len()).expect("test JSON fits in a v2 frame");
    let mut framed = Vec::with_capacity(4 + json.len());
    framed.extend_from_slice(&length.to_be_bytes());
    framed.extend_from_slice(json.as_bytes());
    framed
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
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"req-attach","operation":"AttachSession","body":{{"session_id":"{session_id}","attempt_id":"{attempt_id}","attach_token":"{attach_token}"}}}}"#
    )
}

fn write_attach_frame(stream: &mut UnixStream, bytes: &[u8]) {
    let length = u32::try_from(bytes.len()).expect("test attach payload fits in u32");
    stream
        .write_all(&length.to_be_bytes())
        .and_then(|()| stream.write_all(bytes))
        .expect("write attach data frame");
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

#[test]
fn exact_credential_and_attempt_support_reconnect_then_explicit_reclamation() {
    let mut daemon = DaemonProcess::start_mock("p5-attach").expect("mock daemon starts");
    let started = daemon
        .call_v2_after_hello(&start_session())
        .expect("StartSession response");
    let started = String::from_utf8(started).expect("StartSession response JSON");
    let session_id = json_field(&started, "session_id");
    let attempt_id = json_field(&started, "attempt_id");
    let attach_token = json_field(&started, "attach_token");

    assert_eq!(
        attach_token.len(),
        64,
        "StartSession must issue a 256-bit credential"
    );
    assert!(!started.contains("provider_resource_id"));
    let replay = String::from_utf8(
        daemon
            .call_v2_after_hello(&start_session())
            .expect("idempotent StartSession replay response"),
    )
    .expect("idempotent StartSession replay JSON");
    assert!(replay.contains(session_id));
    assert!(
        !replay.contains("attach_token"),
        "a replay must not recover a bearer credential"
    );
    let inspected = String::from_utf8(
        daemon
            .call_v2_after_hello(&frame(
                r#"{"protocol":{"major":2,"minor":0},"request_id":"req-attach-inspect","operation":"InspectSessions","body":{}}"#,
            ))
            .expect("InspectSessions response"),
    )
    .expect("InspectSessions response JSON");
    assert!(
        !inspected.contains(attach_token),
        "inspect responses must never disclose an attachment credential"
    );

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
    assert!(acknowledgement.contains(r#""phase":"running"#));
    assert!(!acknowledgement.contains("attach_token"));

    write_attach_frame(&mut stream, b"build-output\n");
    finish_attach_input(&mut stream);
    assert_eq!(read_attach_frame(&mut stream), b"build-output\n");
    assert!(read_attach_frame(&mut stream).is_empty());
    let mut eof = [0_u8; 1];
    assert_eq!(
        stream
            .read(&mut eof)
            .expect("server closes after clean detach"),
        0
    );

    let after_detach = daemon.call_v1("PS\n").expect("inspect retained session");
    assert!(after_detach.contains("\trunning\t"), "{after_detach}");

    let mut reattached = daemon
        .connect_v2_after_hello()
        .expect("negotiate reconnect AttachSession connection");
    write_v2_frame(
        &mut reattached,
        &attach_request(session_id, attempt_id, attach_token),
    )
    .expect("write reconnect AttachSession");
    assert!(
        String::from_utf8(read_v2_frame(&mut reattached).expect("reconnect ack"))
            .expect("reconnect ack JSON")
            .contains(r#""ok":true"#)
    );
    finish_attach_input(&mut reattached);
    assert!(read_attach_frame(&mut reattached).is_empty());
    assert_eq!(
        reattached
            .read(&mut eof)
            .expect("server closes after reconnect"),
        0
    );

    let stopped = String::from_utf8(
        daemon
            .call_v2_after_hello(&frame(&format!(
                r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"req-attach-stop","operation":"StopSession","body":{{"session_id":"{session_id}"}}}}"#
            )))
            .expect("StopSession response"),
    )
    .expect("StopSession response JSON");
    assert!(stopped.contains(r#""phase":"destroyed"#));
    assert!(!stopped.contains("attach_token"));
}

#[test]
fn bad_credential_does_not_touch_provider_or_consume_the_one_valid_attach() {
    let mut daemon = DaemonProcess::start_mock("p5-attach-auth").expect("mock daemon starts");
    let started = daemon
        .call_v2_after_hello(&start_session())
        .expect("StartSession response");
    let started = String::from_utf8(started).expect("StartSession response JSON");
    let session_id = json_field(&started, "session_id");
    let attempt_id = json_field(&started, "attempt_id");
    let attach_token = json_field(&started, "attach_token");
    let wrong_token = "0".repeat(64);
    assert_ne!(attach_token, wrong_token);

    let mut denied = daemon
        .connect_v2_after_hello()
        .expect("negotiate rejected attach connection");
    write_v2_frame(
        &mut denied,
        &attach_request(session_id, attempt_id, &wrong_token),
    )
    .expect("write rejected AttachSession");
    let denied = String::from_utf8(read_v2_frame(&mut denied).expect("rejected attach response"))
        .expect("rejected attach JSON");
    assert!(denied.contains(r#""ok":false"#));
    assert!(denied.contains(r#""code":"attach_rejected"#));
    assert!(!denied.contains(attach_token));

    let before_valid_attach = daemon.call_v1("PS\n").expect("inspect denied attach state");
    assert!(
        before_valid_attach.contains("\tbooting\t"),
        "{before_valid_attach}"
    );

    let mut stream = daemon
        .connect_v2_after_hello()
        .expect("negotiate valid AttachSession connection");
    write_v2_frame(
        &mut stream,
        &attach_request(session_id, attempt_id, attach_token),
    )
    .expect("write valid AttachSession");
    assert!(
        String::from_utf8(read_v2_frame(&mut stream).expect("valid attach ack"))
            .expect("valid attach ack JSON")
            .contains(r#""ok":true"#)
    );
    finish_attach_input(&mut stream);
    assert!(read_attach_frame(&mut stream).is_empty());
}

#[test]
fn invalid_attach_frame_forces_terminal_cleanup() {
    let mut daemon = DaemonProcess::start_mock("p5-attach-frame").expect("mock daemon starts");
    let started = daemon
        .call_v2_after_hello(&start_session())
        .expect("StartSession response");
    let started = String::from_utf8(started).expect("StartSession response JSON");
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
    assert!(
        String::from_utf8(read_v2_frame(&mut stream).expect("AttachSession ack"))
            .expect("AttachSession ack JSON")
            .contains(r#""ok":true"#)
    );
    stream
        .write_all(&(64_u32 * 1024 + 1).to_be_bytes())
        .expect("write oversized attach prefix");
    assert!(read_attach_frame(&mut stream).is_empty());
    let mut eof = [0_u8; 1];
    assert_eq!(stream.read(&mut eof).expect("server closes bad stream"), 0);

    let mut sessions = String::new();
    for _ in 0..25 {
        sessions = daemon
            .call_v1("PS\n")
            .expect("inspect rejected frame cleanup");
        if sessions.contains("\tdestroyed\t") {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(sessions.contains("\tdestroyed\t"), "{sessions}");
}
