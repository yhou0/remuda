//! Phase 2A: the public daemon path through a controllable Tart executable.

mod support;

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::json;
use support::{DaemonProcess, HarnessDirectory, read_v2_frame, write_v2_frame};

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct FakeTart {
    directory: PathBuf,
    binary: PathBuf,
}

impl FakeTart {
    fn new() -> Self {
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let directory =
            std::env::temp_dir().join(format!("remuda-tart-e2e-{}-{sequence}", std::process::id()));
        fs::create_dir(&directory).expect("create fake Tart directory");
        let binary = directory.join("fake-tart");
        fs::write(
            &binary,
            r#"#!/bin/sh
for argument in "$@"; do
  printf '%s\n' "$argument" >> "$0.calls"
done
printf '%s\n' -- >> "$0.calls"
case "$1" in
  clone) if [ -f "$0.fail_clone" ]; then printf 'name collision' >&2; exit 17; fi; printf '%s' "$3" > "$0.vm" ;;
  run) if [ -f "$0.fail_run" ]; then exit 23; fi; if [ -f "$0.short_fail_run" ]; then sleep 0.05; exit 23; fi; if [ -f "$0.short_run" ]; then sleep 1; exit 0; fi; sleep 5 ;;
  list) if [ -f "$0.bad_list" ]; then printf '%s\n' remuda-not-a-valid-session-id; exit 0; fi; if [ -f "$0.slow_list" ]; then sleep 2; fi; if [ -f "$0.vm" ]; then cat "$0.vm"; fi ;;
  stop) exit 0 ;;
  delete) rm -f "$0.vm" ;;
  exec) if [ -f "$0.fail_exec" ]; then printf 'Guest Agent unavailable' >&2; exit 18; fi; cat ;;
  *) exit 0 ;;
esac
"#,
        )
        .expect("write fake Tart executable");
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o700))
            .expect("make fake Tart executable");
        Self { directory, binary }
    }

    fn calls(&self) -> String {
        fs::read_to_string(format!("{}.calls", self.binary.display())).expect("fake Tart call log")
    }

    fn fail_next_run(&self) {
        fs::write(format!("{}.fail_run", self.binary.display()), [])
            .expect("mark Tart run failure");
    }

    fn fail_next_clone(&self) {
        fs::write(format!("{}.fail_clone", self.binary.display()), [])
            .expect("mark Tart clone failure");
    }

    fn slow_list(&self) {
        fs::write(format!("{}.slow_list", self.binary.display()), []).expect("mark slow Tart list");
    }

    fn malformed_list(&self) {
        fs::write(format!("{}.bad_list", self.binary.display()), [])
            .expect("mark malformed Tart list");
    }

    fn short_run(&self) {
        fs::write(format!("{}.short_run", self.binary.display()), []).expect("mark short Tart run");
    }

    fn short_fail_run(&self) {
        fs::write(format!("{}.short_fail_run", self.binary.display()), [])
            .expect("mark short-lived Tart run failure");
    }

    fn fail_guest_agent(&self) {
        fs::write(format!("{}.fail_exec", self.binary.display()), [])
            .expect("mark Tart Guest Agent unavailable");
    }

    fn vm_exists(&self) -> bool {
        PathBuf::from(format!("{}.vm", self.binary.display())).exists()
    }

    fn delete_vm_externally(&self) {
        fs::remove_file(format!("{}.vm", self.binary.display()))
            .expect("simulate external Tart VM deletion");
    }
}

impl Drop for FakeTart {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn frame(json: &str) -> Vec<u8> {
    let length = u32::try_from(json.len()).expect("test request fits v2 frame");
    let mut framed = Vec::with_capacity(4 + json.len());
    framed.extend_from_slice(&length.to_be_bytes());
    framed.extend_from_slice(json.as_bytes());
    framed
}

fn start_session() -> Vec<u8> {
    frame(
        r#"{"protocol":{"major":2,"minor":0},"request_id":"req-tart-start","operation":"StartSession","body":{"attempt_id":"att-tart-e2e","idempotency_key":"idem-tart-e2e","image":{"reference":"ghcr.io/example/macos","digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"required_capabilities":{"os":"darwin","xcode":"16.4","simulator":"ios-18"}}}"#,
    )
}

fn start_session_with_workspace(root: &str) -> Vec<u8> {
    let request = json!({
        "protocol": {"major": 2, "minor": 0},
        "request_id": "req-tart-workspace-start",
        "operation": "StartSession",
        "body": {
            "attempt_id": "att-tart-workspace",
            "idempotency_key": "idem-tart-workspace",
            "image": {
                "reference": "ghcr.io/example/macos",
                "digest": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
            },
            "required_capabilities": {"os": "darwin", "xcode": "16.4", "simulator": "ios-18"},
            "workspace": {"mode": "host_mounted", "host_root": root}
        }
    });
    frame(&serde_json::to_string(&request).expect("encode Tart workspace request"))
}

fn stop_session(session_id: &str) -> Vec<u8> {
    frame(&format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"req-tart-stop","operation":"StopSession","body":{{"session_id":"{session_id}"}}}}"#
    ))
}

fn session_id(response: &str) -> &str {
    response
        .split(r#""session_id":""#)
        .nth(1)
        .and_then(|tail| tail.split('"').next())
        .expect("StartSession response contains a session ID")
}

fn attach_request(id: &str, attempt_id: &str, attach_token: &str) -> String {
    format!(
        r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"req-tart-attach","operation":"AttachSession","body":{{"session_id":"{id}","attempt_id":"{attempt_id}","attach_token":"{attach_token}"}}}}"#
    )
}

fn write_attach_frame(stream: &mut std::os::unix::net::UnixStream, bytes: &[u8]) {
    let length = u32::try_from(bytes.len()).expect("attach payload fits in u32");
    stream
        .write_all(&length.to_be_bytes())
        .and_then(|()| stream.write_all(bytes))
        .expect("write Tart attach frame");
}

fn read_attach_frame(stream: &mut std::os::unix::net::UnixStream) -> Vec<u8> {
    use std::io::Read;
    let mut prefix = [0_u8; 4];
    stream
        .read_exact(&mut prefix)
        .expect("read Tart attach length");
    let length = u32::from_be_bytes(prefix) as usize;
    let mut payload = vec![0_u8; length];
    stream
        .read_exact(&mut payload)
        .expect("read Tart attach body");
    payload
}

#[test]
fn public_daemon_path_uses_safe_tart_argv_and_reclaims_the_backing_process() {
    let fake = FakeTart::new();
    let mut daemon =
        DaemonProcess::start_tart("tart-provider", &fake.binary).expect("fake Tart daemon starts");

    let started = daemon
        .call_v2_after_hello(&start_session())
        .expect("StartSession response through Tart provider");
    let started = String::from_utf8(started).expect("StartSession JSON response");
    assert!(started.contains(r#""ok":true"#));
    assert!(started.contains(r#""phase":"booting""#));
    let session_id = session_id(&started).to_owned();
    let vm_name = format!("remuda-{session_id}");

    let stop_request = stop_session(&session_id);
    let stop_json = String::from_utf8(stop_request[4..].to_vec()).expect("StopSession JSON");
    let stopped = daemon
        .call_v2_after_hello(&stop_request)
        .expect("StopSession response through Tart provider");
    let stopped = String::from_utf8(stopped).expect("StopSession JSON response");
    assert!(
        stopped.contains(r#""ok":true"#),
        "request={stop_json}\nresponse={stopped}"
    );
    assert!(stopped.contains(r#""phase":"destroyed""#));
    daemon.assert_running().expect("daemon remains healthy");

    let calls = fake.calls();
    assert!(calls.contains(&format!(
        "clone\nghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n{vm_name}\n--\n"
    )));
    assert!(calls.contains(&format!("run\n--no-graphics\n{vm_name}\n--\n")));
    assert!(calls.contains(&format!("stop\n{vm_name}\n--\n")));
    assert!(calls.contains(&format!("delete\n{vm_name}\n--\n")));
}

#[test]
fn public_tart_attach_bridges_guest_exec_and_reclaims_the_attachment_process() {
    let fake = FakeTart::new();
    let mut daemon =
        DaemonProcess::start_tart("tart-attach", &fake.binary).expect("fake Tart daemon starts");
    let started = daemon
        .call_v2_after_hello(&start_session())
        .expect("StartSession response");
    let started = String::from_utf8(started).expect("StartSession JSON response");
    let session_id = session_id(&started).to_owned();
    let attach_token = started
        .split(r#""attach_token":""#)
        .nth(1)
        .and_then(|tail| tail.split('"').next())
        .expect("initial StartSession response contains attach token")
        .to_owned();

    let mut stream = daemon
        .connect_v2_after_hello()
        .expect("negotiate Tart AttachSession connection");
    write_v2_frame(
        &mut stream,
        &attach_request(&session_id, "att-tart-e2e", &attach_token),
    )
    .expect("write Tart AttachSession request");
    let acknowledgement = String::from_utf8(read_v2_frame(&mut stream).expect("attach ack"))
        .expect("attach ack JSON");
    assert!(
        acknowledgement.contains(r#""ok":true"#),
        "{acknowledgement}"
    );

    write_attach_frame(&mut stream, b"physical-boundary-probe\n");
    write_attach_frame(&mut stream, &[]);
    assert_eq!(read_attach_frame(&mut stream), b"physical-boundary-probe\n");
    assert!(read_attach_frame(&mut stream).is_empty());

    let stopped = daemon
        .call_v2_after_hello(&stop_session(&session_id))
        .expect("stop Tart session");
    let stopped = String::from_utf8(stopped).expect("stop JSON");
    assert!(stopped.contains(r#""phase":"destroyed""#), "{stopped}");
    assert!(
        fake.calls()
            .contains(&format!("exec\n-i\nremuda-{session_id}\n/bin/cat\n--\n"))
    );
    assert!(!fake.vm_exists());
}

#[test]
fn public_tart_start_passes_the_declared_workspace_to_the_guest_mount_boundary() {
    let fake = FakeTart::new();
    let workspace = HarnessDirectory::new("tart-workspace-root").expect("workspace directory");
    let root = workspace.path.to_str().expect("UTF-8 workspace root");
    let mut daemon =
        DaemonProcess::start_tart("tart-workspace", &fake.binary).expect("fake Tart daemon");
    let started = daemon
        .call_v2_after_hello(&start_session_with_workspace(root))
        .expect("workspace StartSession response");
    let started = String::from_utf8(started).expect("workspace StartSession JSON");
    let session_id = session_id(&started).to_owned();
    let stopped = daemon
        .call_v2_after_hello(&stop_session(&session_id))
        .expect("workspace StopSession response");
    assert!(
        String::from_utf8(stopped)
            .expect("workspace StopSession JSON")
            .contains(r#""phase":"destroyed""#)
    );
    assert!(fake.calls().contains(&format!(
        "run\n--no-graphics\n--dir\n{root}\nremuda-{session_id}\n--\n"
    )));
    assert!(!fake.vm_exists());
}

#[test]
fn public_daemon_compensates_a_clone_when_tart_run_exits_immediately() {
    let fake = FakeTart::new();
    fake.fail_next_run();
    let mut daemon =
        DaemonProcess::start_tart("tart-provider-failure", &fake.binary).expect("fake Tart daemon");

    let response = daemon
        .call_v2_after_hello(&start_session())
        .expect("StartSession failure response through Tart provider");
    let response = String::from_utf8(response).expect("StartSession failure JSON response");
    assert!(response.contains(r#""ok":false"#), "{response}");
    assert!(response.contains(r#""operation":"StartSession""#));
    assert!(
        !fake.vm_exists(),
        "failed launch must not leave a clone behind"
    );
    daemon.assert_running().expect("daemon remains healthy");

    let sessions = daemon.call_v1("PS\n").expect("inspect durable sessions");
    assert!(sessions.contains("\tdestroyed\t"), "{sessions}");
    let calls = fake.calls();
    assert!(calls.contains("clone\nghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n"));
    assert!(calls.contains("run\n--no-graphics\n"));
    assert!(calls.contains("delete\nremuda-ses_"));
}

#[test]
fn public_daemon_compensates_a_short_lived_tart_run_failure_before_boot_confirmation() {
    let fake = FakeTart::new();
    fake.short_fail_run();
    let mut daemon =
        DaemonProcess::start_tart("tart-short-failure", &fake.binary).expect("fake Tart daemon");

    let response = daemon
        .call_v2_after_hello(&start_session())
        .expect("StartSession failure response through Tart provider");
    let response = String::from_utf8(response).expect("StartSession failure JSON response");
    assert!(response.contains(r#""ok":false"#), "{response}");
    assert!(response.contains(r#""operation":"StartSession""#));
    assert!(
        !fake.vm_exists(),
        "failed launch must not leave a clone behind"
    );
    daemon.assert_running().expect("daemon remains healthy");

    let sessions = daemon.call_v1("PS\n").expect("inspect durable sessions");
    assert!(sessions.contains("\tdestroyed\t"), "{sessions}");
}

#[test]
fn public_daemon_compensates_when_tart_guest_agent_never_becomes_ready() {
    let fake = FakeTart::new();
    fake.fail_guest_agent();
    let mut daemon = DaemonProcess::start_tart_with_command_timeout(
        "tart-guest-agent-failure",
        &fake.binary,
        2_000,
    )
    .expect("fake Tart daemon");

    let response = daemon
        .call_v2_after_hello(&start_session())
        .expect("StartSession readiness failure response");
    let response = String::from_utf8(response).expect("StartSession readiness failure JSON");
    assert!(response.contains(r#""ok":false"#), "{response}");
    assert!(response.contains("Guest Agent unavailable"), "{response}");
    assert!(
        !fake.vm_exists(),
        "unready guest must not leave a clone behind"
    );
    daemon.assert_running().expect("daemon remains healthy");

    let calls = fake.calls();
    assert!(calls.contains("exec\nremuda-ses_"), "{calls}");
    assert!(calls.contains("delete\nremuda-ses_"), "{calls}");
}

#[test]
fn public_daemon_does_not_run_or_delete_after_a_tart_clone_name_collision() {
    let fake = FakeTart::new();
    fake.fail_next_clone();
    let mut daemon =
        DaemonProcess::start_tart("tart-collision", &fake.binary).expect("fake Tart daemon");

    let response = daemon
        .call_v2_after_hello(&start_session())
        .expect("StartSession collision response");
    let response = String::from_utf8(response).expect("StartSession collision JSON response");
    assert!(response.contains(r#""ok":false"#), "{response}");
    assert!(response.contains("tart clone exited"), "{response}");
    assert!(!fake.vm_exists(), "collision must not claim a VM as ours");
    daemon.assert_running().expect("daemon remains healthy");

    let calls = fake.calls();
    assert!(calls.contains("clone\n"), "{calls}");
    assert!(
        !calls.contains("run\n"),
        "clone collision must not start a VM: {calls}"
    );
    assert!(
        !calls.contains("delete\n"),
        "clone collision must not delete a potentially foreign VM: {calls}"
    );
}

#[test]
fn public_stop_converges_after_external_tart_vm_deletion() {
    let fake = FakeTart::new();
    let mut daemon = DaemonProcess::start_tart("tart-loss", &fake.binary).expect("daemon");
    let started = daemon
        .call_v2_after_hello(&start_session())
        .expect("StartSession response");
    let started = String::from_utf8(started).expect("StartSession JSON response");
    let session_id = session_id(&started).to_owned();
    assert!(
        fake.vm_exists(),
        "the fake clone must exist before external loss"
    );
    fake.delete_vm_externally();

    let stopped = daemon
        .call_v2_after_hello(&stop_session(&session_id))
        .expect("StopSession response after external loss");
    let stopped = String::from_utf8(stopped).expect("StopSession JSON response");
    assert!(stopped.contains(r#""ok":true"#), "{stopped}");
    assert!(stopped.contains(r#""phase":"destroyed""#));

    let repeated = daemon
        .call_v2_after_hello(&stop_session(&session_id))
        .expect("repeated StopSession response");
    let repeated = String::from_utf8(repeated).expect("repeated StopSession JSON response");
    assert!(repeated.contains(r#""ok":true"#), "{repeated}");
    assert!(repeated.contains(r#""phase":"destroyed""#));
    daemon.assert_running().expect("daemon remains healthy");
}

#[test]
fn daemon_startup_times_out_when_tart_reconciliation_list_stalls() {
    let fake = FakeTart::new();
    fake.slow_list();

    let error =
        match DaemonProcess::start_tart_with_command_timeout("tart-timeout", &fake.binary, 100) {
            Ok(_) => panic!("daemon must not start with a stalled Tart reconciliation list"),
            Err(error) => error,
        };

    assert!(
        error.contains("tart list timed out after 100 ms"),
        "{error}"
    );
}

#[test]
fn daemon_startup_rejects_malformed_managed_tart_inventory() {
    let fake = FakeTart::new();
    fake.malformed_list();

    let error = match DaemonProcess::start_tart("tart-bad-list", &fake.binary) {
        Ok(_) => panic!("daemon must not start with malformed managed provider evidence"),
        Err(error) => error,
    };

    assert!(error.contains("invalid Remuda VM name"), "{error}");
}

#[test]
fn restart_reconciliation_marks_an_externally_lost_tart_vm_failed_without_recloning() {
    let fake = FakeTart::new();
    fake.short_run();
    let state = HarnessDirectory::new("tart-restart").expect("state directory");
    let state_dir = state.path.join("state");
    {
        let mut daemon =
            DaemonProcess::start_tart_with_state("tart-first", &state_dir, &fake.binary)
                .expect("first fake Tart daemon");
        let started = daemon
            .call_v2_after_hello(&start_session())
            .expect("StartSession response");
        let started = String::from_utf8(started).expect("StartSession JSON response");
        assert!(started.contains(r#""phase":"booting""#));
        std::thread::sleep(Duration::from_millis(150));
        fake.delete_vm_externally();
    }

    let mut restarted =
        DaemonProcess::start_tart_with_state("tart-second", &state_dir, &fake.binary)
            .expect("restarted fake Tart daemon");
    let sessions = restarted.call_v1("PS\n").expect("inspect reconciled state");
    assert!(sessions.contains("\tfailed\t"), "{sessions}");
    restarted
        .assert_running()
        .expect("restarted daemon remains healthy");

    assert_eq!(
        fake.calls().matches("clone\n").count(),
        1,
        "reconciliation must not create a replacement VM"
    );
}
