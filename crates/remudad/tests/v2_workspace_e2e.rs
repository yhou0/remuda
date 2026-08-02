//! Public v2 workspace authority, traversal, and bounded-read coverage.

mod support;

use std::fs;
use std::os::unix::fs::symlink;
use support::{DaemonProcess, HarnessDirectory};

fn frame(json: &str) -> Vec<u8> {
    let length = u32::try_from(json.len()).expect("test JSON fits in a v2 frame");
    let mut framed = Vec::with_capacity(4 + json.len());
    framed.extend_from_slice(&length.to_be_bytes());
    framed.extend_from_slice(json.as_bytes());
    framed
}

fn operation(request_id: &str, operation: &str, body: &str) -> Vec<u8> {
    frame(&format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"{request_id}","operation":"{operation}","body":{body}}}"#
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
fn durable_workspace_authority_supports_public_list_stat_read_and_rejects_symlink_escape() {
    let workspace = HarnessDirectory::new("v2-workspace-root").expect("workspace directory");
    fs::create_dir(workspace.path.join("artifacts")).expect("create artifact directory");
    fs::write(
        workspace.path.join("artifacts").join("result.bin"),
        b"hello\xff",
    )
    .expect("write workspace fixture");
    let outside = HarnessDirectory::new("v2-workspace-outside").expect("outside directory");
    fs::write(outside.path.join("secret.txt"), b"outside-secret").expect("write outside fixture");
    symlink(&outside.path, workspace.path.join("escape")).expect("make escaping symlink");

    let state = HarnessDirectory::new("v2-workspace-state").expect("state directory");
    let mut daemon =
        DaemonProcess::start_mock_with_state("v2-workspace", &state.path).expect("mock daemon");
    let root = workspace.path.to_str().expect("UTF-8 workspace root");
    let started = daemon
        .call_v2_after_hello(&operation(
            "req-workspace-start",
            "StartSession",
            &format!(
                r#"{{"attempt_id":"att-workspace-e2e","idempotency_key":"idem-workspace-e2e","image":{{"reference":"ghcr.io/example/macos","digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}},"required_capabilities":{{"os":"darwin","xcode":"16.4","simulator":"ios-18"}},"workspace":{{"mode":"host_mounted","host_root":"{root}"}}}}"#
            ),
        ))
        .expect("StartSession response");
    let started = String::from_utf8(started).expect("StartSession JSON response");
    let session_id = session_id(&started).to_owned();

    let listed = daemon
        .call_v2_after_hello(&operation(
            "req-workspace-list",
            "ListWorkspace",
            &format!(r#"{{"session_id":"{session_id}","path":"artifacts","maximum_entries":10}}"#),
        ))
        .expect("ListWorkspace response");
    let listed = String::from_utf8(listed).expect("ListWorkspace JSON response");
    assert!(listed.contains(r#""workspace_authority":"host_mounted""#));
    assert!(listed.contains(r#""name":"result.bin""#));
    assert!(listed.contains(r#""kind":"file""#));

    let stat_response = daemon
        .call_v2_after_hello(&operation(
            "req-workspace-stat",
            "StatWorkspace",
            &format!(r#"{{"session_id":"{session_id}","path":"artifacts/result.bin"}}"#),
        ))
        .expect("StatWorkspace response");
    let stat_response = String::from_utf8(stat_response).expect("StatWorkspace JSON response");
    assert!(stat_response.contains(r#""kind":"file""#));
    assert!(stat_response.contains(r#""size_bytes":6"#));

    let read = daemon
        .call_v2_after_hello(&operation(
            "req-workspace-read",
            "ReadWorkspace",
            &format!(
                r#"{{"session_id":"{session_id}","path":"artifacts/result.bin","offset":1,"byte_limit":5}}"#
            ),
        ))
        .expect("ReadWorkspace response");
    let read = String::from_utf8(read).expect("ReadWorkspace JSON response");
    assert!(read.contains(r#""encoding":"base64""#));
    assert!(read.contains(r#""data":"ZWxsb/8=""#));

    let escaping = daemon
        .call_v2_after_hello(&operation(
            "req-workspace-escape",
            "ReadWorkspace",
            &format!(
                r#"{{"session_id":"{session_id}","path":"escape/secret.txt","offset":0,"byte_limit":64}}"#
            ),
        ))
        .expect("unsafe workspace response");
    let escaping = String::from_utf8(escaping).expect("unsafe workspace JSON response");
    assert!(escaping.contains(r#""ok":false"#), "response: {escaping}");
    assert!(escaping.contains(r#""code":"workspace_access_rejected""#));
    assert!(!escaping.contains("outside-secret"));

    let stopped = daemon
        .call_v2_after_hello(&operation(
            "req-workspace-stop",
            "StopSession",
            &format!(r#"{{"session_id":"{session_id}"}}"#),
        ))
        .expect("StopSession response");
    assert!(
        String::from_utf8(stopped)
            .expect("StopSession JSON response")
            .contains(r#""phase":"destroyed""#)
    );
    assert_eq!(
        fs::read(workspace.path.join("artifacts").join("result.bin")).expect("read preserved root"),
        b"hello\xff"
    );
}
