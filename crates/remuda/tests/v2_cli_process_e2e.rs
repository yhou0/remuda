//! Public CLI-process coverage for the Hello-first v2 start path.

use remudad::{Daemon, MemoryStore, MockProvider, handle_connection};
use std::fs;
use std::io::Write;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[test]
fn help_and_command_help_are_available_without_a_daemon_or_socket() {
    let top_level = Command::new(env!("CARGO_BIN_EXE_remuda"))
        .arg("--help")
        .output()
        .expect("run top-level CLI help");
    assert!(top_level.status.success());
    let top_level_stdout = String::from_utf8(top_level.stdout).expect("help output is UTF-8");
    assert!(top_level_stdout.contains("Remuda — host-local isolated session runtime"));
    assert!(
        top_level_stdout.contains("start             Start one digest-pinned workload session")
    );
    assert!(
        top_level_stdout
            .contains("mcp serve         Experimental readiness-only compatibility entrypoint")
    );

    let command_help = Command::new(env!("CARGO_BIN_EXE_remuda"))
        .args(["help", "start"])
        .output()
        .expect("run start command help");
    assert!(command_help.status.success());
    let command_help_stdout =
        String::from_utf8(command_help.stdout).expect("command help is UTF-8");
    assert!(command_help_stdout.contains("digest-pinned"));
    assert!(command_help_stdout.contains("Capabilities are exact matches"));
}

#[test]
fn no_arguments_is_a_successful_discovery_path_and_invalid_start_is_actionable() {
    let no_arguments = Command::new(env!("CARGO_BIN_EXE_remuda"))
        .output()
        .expect("run CLI without arguments");
    assert!(no_arguments.status.success());
    assert!(
        String::from_utf8(no_arguments.stdout)
            .expect("no-argument output is UTF-8")
            .contains("Usage:")
    );

    let invalid_start = Command::new(env!("CARGO_BIN_EXE_remuda"))
        .args(["start", "--attempt-id", "att-cli-invalid"])
        .output()
        .expect("run invalid start");
    assert!(!invalid_start.status.success());
    let stderr = String::from_utf8(invalid_start.stderr).expect("invalid-start stderr is UTF-8");
    assert!(stderr.contains("missing required --idempotency-key"));
    assert!(stderr.contains("remuda --help"));
}

#[test]
fn incompatible_cli_start_returns_a_typed_error_without_provider_side_effect() {
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let directory = std::env::temp_dir().join(format!("rcc-{}-{sequence}", std::process::id()));
    fs::create_dir(&directory).expect("create test directory");
    let socket = directory.join("remudad.sock");
    let listener = UnixListener::bind(&socket).expect("bind test socket");
    let provider = MockProvider::default();
    let daemon = Arc::new(Daemon::new(provider.clone(), MemoryStore::default(), 1));
    let handler = Arc::clone(&daemon);
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept CLI connection");
        handle_connection(&handler, stream).expect("handle CLI connection");
    });

    let output = Command::new(env!("CARGO_BIN_EXE_remuda"))
        .args([
            "--socket",
            socket.to_str().expect("UTF-8 socket path"),
            "start",
            "--attempt-id",
            "att-cli-capability-failure",
            "--idempotency-key",
            "idem-cli-capability-failure",
            "--image",
            "ghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "--capability",
            "os=darwin",
            "--capability",
            "xcode=15.4",
        ])
        .output()
        .expect("run incompatible CLI start");

    server.join().expect("server completed");
    assert!(!output.status.success());
    let stdout = String::from_utf8(output.stdout).expect("CLI output is UTF-8");
    assert!(stdout.contains(r#""ok": false"#));
    assert!(stdout.contains(r#""class": "capability_unsatisfiable"#));
    let stderr = String::from_utf8(output.stderr).expect("CLI error is UTF-8");
    assert!(stderr.contains("v2 StartSession failed"));
    assert_eq!(
        provider.create_calls(),
        0,
        "rejected capability must not create"
    );
    assert!(
        daemon
            .sessions()
            .expect("inspect durable sessions")
            .is_empty()
    );

    remove_directory(directory);
}

#[test]
fn start_command_negotiates_v2_and_creates_the_durable_attempt() {
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let directory = std::env::temp_dir().join(format!(
        "remuda-cli-process-test-{}-{sequence}",
        std::process::id()
    ));
    fs::create_dir(&directory).expect("create test directory");
    let socket = directory.join("remudad.sock");
    let listener = UnixListener::bind(&socket).expect("bind test socket");
    let daemon = Arc::new(Daemon::new(
        MockProvider::default(),
        MemoryStore::default(),
        1,
    ));
    let handler = Arc::clone(&daemon);
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept CLI connection");
        handle_connection(&handler, stream).expect("handle CLI connection");
    });

    let output = Command::new(env!("CARGO_BIN_EXE_remuda"))
        .args([
            "--socket",
            socket.to_str().expect("UTF-8 socket path"),
            "start",
            "--attempt-id",
            "att-cli-process",
            "--idempotency-key",
            "idem-cli-process",
            "--image",
            "ghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "--capability",
            "os=darwin",
            "--capability",
            "xcode=16.4",
            "--capability",
            "simulator=ios-18",
        ])
        .output()
        .expect("run remuda CLI");

    server.join().expect("server completed");
    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("CLI output is UTF-8");
    assert!(stdout.contains(r#""attempt_id": "att-cli-process""#));
    assert!(stdout.contains(r#""phase": "booting""#));
    let sessions = daemon.sessions().expect("read durable session");
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].attempt_id.as_str(), "att-cli-process");

    remove_directory(directory);
}

#[test]
fn workspace_read_command_uses_the_session_bound_root_over_the_public_cli() {
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let directory = std::env::temp_dir().join(format!(
        "remuda-cli-workspace-process-test-{}-{sequence}",
        std::process::id()
    ));
    let workspace_root = directory.join("workspace");
    fs::create_dir(&directory).expect("create test directory");
    fs::create_dir(&workspace_root).expect("create workspace root");
    fs::create_dir(workspace_root.join("artifacts")).expect("create artifact directory");
    fs::write(
        workspace_root.join("artifacts").join("result.bin"),
        b"hello\xff",
    )
    .expect("write workspace fixture");
    let socket = directory.join("remudad.sock");
    let listener = UnixListener::bind(&socket).expect("bind test socket");
    let daemon = Arc::new(Daemon::new(
        MockProvider::default(),
        MemoryStore::default(),
        1,
    ));
    let handler = Arc::clone(&daemon);
    let server = thread::spawn(move || {
        for _ in 0..4 {
            let (stream, _) = listener.accept().expect("accept CLI connection");
            handle_connection(&handler, stream).expect("handle CLI connection");
        }
    });

    assert!(
        start_workspace_cli(&socket, &workspace_root)
            .contains(r#""attempt_id": "att-cli-workspace-process""#)
    );
    let session = daemon.sessions().expect("read durable session");
    assert_eq!(session.len(), 1);
    assert_eq!(
        session[0]
            .workspace_root
            .as_ref()
            .expect("durable workspace authority")
            .as_path(),
        workspace_root
    );

    let listed = run_cli(
        &socket,
        &[
            "workspace-list",
            session[0].id.as_str(),
            "artifacts",
            "--limit",
            "10",
        ],
        "workspace list",
    );
    assert!(listed.contains(r#""name": "result.bin""#));

    let stated = run_cli(
        &socket,
        &[
            "workspace-stat",
            session[0].id.as_str(),
            "artifacts/result.bin",
        ],
        "workspace stat",
    );
    assert!(stated.contains(r#""kind": "file""#));
    assert!(stated.contains(r#""size_bytes": 6"#));

    let read = run_cli(
        &socket,
        &[
            "workspace-read",
            session[0].id.as_str(),
            "artifacts/result.bin",
            "--offset",
            "1",
            "--byte-limit",
            "5",
        ],
        "workspace read",
    );

    server.join().expect("server completed");
    assert!(read.contains(r#""workspace_authority": "host_mounted""#));
    assert!(read.contains(r#""encoding": "base64""#));
    assert!(read.contains(r#""data": "ZWxsb/8=""#));

    remove_directory(directory);
}

#[test]
fn attach_command_authenticates_and_forwards_opaque_bytes_through_the_mock_echo() {
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let directory = std::env::temp_dir().join(format!(
        "remuda-cli-attach-process-test-{}-{sequence}",
        std::process::id()
    ));
    fs::create_dir(&directory).expect("create test directory");
    let socket = directory.join("remudad.sock");
    let listener = UnixListener::bind(&socket).expect("bind daemon socket");
    let daemon = Arc::new(Daemon::new(
        MockProvider::default(),
        MemoryStore::default(),
        1,
    ));
    let handler = Arc::clone(&daemon);
    let server = thread::spawn(move || {
        for _ in 0..3 {
            let (stream, _) = listener.accept().expect("accept CLI connection");
            handle_connection(&handler, stream).expect("handle CLI connection");
        }
    });

    let started = run_cli(
        &socket,
        &[
            "start",
            "--attempt-id",
            "att-cli-attach-process",
            "--idempotency-key",
            "idem-cli-attach-process",
            "--image",
            "ghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "--capability",
            "os=darwin",
            "--capability",
            "xcode=16.4",
            "--capability",
            "simulator=ios-18",
        ],
        "attach start",
    );
    let session_id = json_field(&started, "session_id");
    let attempt_id = json_field(&started, "attempt_id");
    let attach_token = json_field(&started, "attach_token");
    let token_file = directory.join("attach-token");
    fs::write(&token_file, attach_token).expect("write caller-owned attach token file");

    let mut attach = Command::new(env!("CARGO_BIN_EXE_remuda"))
        .arg("--socket")
        .arg(&socket)
        .args([
            "attach",
            session_id,
            "--attempt-id",
            attempt_id,
            "--attach-token-file",
            token_file.to_str().expect("UTF-8 token file path"),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn remuda attach CLI");
    attach
        .stdin
        .take()
        .expect("attach stdin")
        .write_all(b"opaque-cli-payload\n")
        .expect("write attach payload");
    let attached = attach
        .wait_with_output()
        .expect("wait for remuda attach CLI");
    assert!(
        attached.status.success(),
        "attach CLI failed: {}",
        String::from_utf8_lossy(&attached.stderr)
    );
    assert_eq!(attached.stdout, b"opaque-cli-payload\n");
    let attach_stderr = String::from_utf8(attached.stderr).expect("attach stderr is UTF-8");
    assert!(attach_stderr.contains("AttachSession ready"));
    assert!(!attach_stderr.contains(attach_token));

    let stopped = run_cli(&socket, &["stop", session_id], "attach stop");
    assert!(stopped.contains(r#""phase": "destroyed""#));

    server.join().expect("server completed");
    remove_directory(directory);
}

fn run_cli(socket: &Path, arguments: &[&str], label: &str) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_remuda"))
        .arg("--socket")
        .arg(socket)
        .args(arguments)
        .output()
        .unwrap_or_else(|error| panic!("run {label} CLI: {error}"));
    assert!(
        output.status.success(),
        "{label} CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap_or_else(|error| panic!("{label} output is UTF-8: {error}"))
}

fn json_field<'a>(response: &'a str, field: &str) -> &'a str {
    response
        .split(&format!(r#""{field}": ""#))
        .nth(1)
        .and_then(|tail| tail.split('"').next())
        .unwrap_or_else(|| panic!("response must contain {field}"))
}

fn start_workspace_cli(socket: &Path, workspace_root: &Path) -> String {
    run_cli(
        socket,
        &[
            "start",
            "--attempt-id",
            "att-cli-workspace-process",
            "--idempotency-key",
            "idem-cli-workspace-process",
            "--image",
            "ghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "--capability",
            "os=darwin",
            "--capability",
            "xcode=16.4",
            "--capability",
            "simulator=ios-18",
            "--workspace-root",
            workspace_root.to_str().expect("UTF-8 workspace path"),
        ],
        "workspace start",
    )
}

fn remove_directory(path: PathBuf) {
    fs::remove_dir_all(path).expect("remove test directory");
}
