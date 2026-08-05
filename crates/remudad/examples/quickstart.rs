//! A copy-pasteable public-boundary Mock quickstart.
//!
//! This example uses the same framed UDS protocol as the CLI, but keeps the setup self-contained
//! so a contributor can run it without Tart, a second terminal, or hand-written session IDs.

use remuda_core::AttemptId;
use remudad::{Daemon, MemoryStore, MockProvider, handle_connection};
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

const IMAGE_DIGEST: &str =
    "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

struct DemoDirectory(PathBuf);

impl DemoDirectory {
    fn create() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after the Unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("remuda-q-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).expect("create quickstart directory");
        Self(path)
    }

    fn workspace(&self) -> PathBuf {
        self.0.join("workspace")
    }

    fn socket(&self) -> PathBuf {
        self.0.join("remudad.sock")
    }
}

impl Drop for DemoDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn main() {
    let directory = DemoDirectory::create();
    fs::create_dir(directory.workspace()).expect("create workspace");
    fs::create_dir(directory.workspace().join("artifacts")).expect("create artifact directory");
    fs::write(
        directory.workspace().join("artifacts").join("result.txt"),
        b"workspace authority\n",
    )
    .expect("write workspace fixture");

    let listener = UnixListener::bind(directory.socket()).expect("bind demo UDS");
    listener.set_nonblocking(false).expect("configure demo UDS");
    let daemon = Arc::new(Daemon::new(
        MockProvider::default(),
        MemoryStore::default(),
        1,
    ));
    let stop_server = Arc::new(AtomicBool::new(false));
    let server_daemon = Arc::clone(&daemon);
    let server_stop = Arc::clone(&stop_server);
    let server = thread::spawn(move || {
        // One connection per public control operation: Start, two Attach calls, List, Read, Stop.
        for _ in 0..6 {
            let (stream, _) = listener.accept().expect("accept demo connection");
            handle_connection(&server_daemon, stream).expect("handle demo connection");
        }
        server_stop.store(true, Ordering::Release);
    });

    let attempt_id = AttemptId::new();
    let start = control(
        &directory.socket(),
        "quickstart-start",
        "StartSession",
        &json!({
            "attempt_id": attempt_id.as_str(),
            "idempotency_key": format!("quickstart-{}", attempt_id.as_str()),
            "image": {"reference": "ghcr.io/example/remuda-macos", "digest": IMAGE_DIGEST},
            "required_capabilities": {
                "os": "darwin",
                "xcode": "16.4",
                "simulator": "ios-18"
            },
            "workspace": {"mode": "host_mounted", "host_root": directory.workspace()}
        }),
    );
    let session_id = string_field(&start, "session_id");
    let attach_token = string_field(&start, "attach_token");
    println!("1. admitted session {session_id} at booting");

    let first = attach(
        &directory.socket(),
        session_id,
        attempt_id.as_str(),
        attach_token,
        b"hello\n",
    );
    assert_eq!(first, b"hello\n");
    println!("2. attached opaque workload bytes and received an echo");

    let second = attach(
        &directory.socket(),
        session_id,
        attempt_id.as_str(),
        attach_token,
        b"reconnected\n",
    );
    assert_eq!(second, b"reconnected\n");
    println!("3. reattached the same immutable attempt without creating another session");

    let listed = control(
        &directory.socket(),
        "quickstart-list",
        "ListWorkspace",
        &json!({"session_id": session_id, "path": "artifacts", "maximum_entries": 10}),
    );
    assert_eq!(listed["ok"], true);
    println!("4. listed the declared host workspace");

    let read = control(
        &directory.socket(),
        "quickstart-read",
        "ReadWorkspace",
        &json!({"session_id": session_id, "path": "artifacts/result.txt", "offset": 0, "byte_limit": 128}),
    );
    assert_eq!(read["ok"], true);
    println!("5. read bounded workspace bytes through session authority");

    let stopped = control(
        &directory.socket(),
        "quickstart-stop",
        "StopSession",
        &json!({"session_id": session_id}),
    );
    assert_eq!(stopped["body"]["phase"], "destroyed");
    println!("6. stopped, destroyed, and released the Mock capacity slot");

    server.join().expect("demo server completed");
    assert!(stop_server.load(Ordering::Acquire));
    println!("cleanup: temporary daemon state and workspace removed");
}

fn control(socket: &Path, request_id: &str, operation: &str, body: &Value) -> Value {
    let mut stream = UnixStream::connect(socket).expect("connect demo UDS");
    write_frame(
        &mut stream,
        &json!({
            "protocol": {"major": 2, "minor": 0},
            "request_id": format!("{request_id}-hello"),
            "operation": "Hello",
            "body": {"client_name": "remuda-quickstart", "supported_versions": [{"major": 2, "minor": 0}]}
        }),
    );
    let hello = read_json_frame(&mut stream);
    assert_eq!(hello["ok"], true, "Hello must succeed: {hello}");
    write_frame(
        &mut stream,
        &json!({
            "protocol": {"major": 2, "minor": 0},
            "request_id": request_id,
            "operation": operation,
            "body": body
        }),
    );
    stream
        .shutdown(std::net::Shutdown::Write)
        .expect("half-close control request");
    let response = read_json_frame(&mut stream);
    assert_eq!(response["ok"], true, "{operation} must succeed: {response}");
    response
}

fn attach(
    socket: &Path,
    session_id: &str,
    attempt_id: &str,
    token: &str,
    payload: &[u8],
) -> Vec<u8> {
    let mut stream = UnixStream::connect(socket).expect("connect attach UDS");
    write_frame(
        &mut stream,
        &json!({
            "protocol": {"major": 2, "minor": 0},
            "request_id": "quickstart-attach-hello",
            "operation": "Hello",
            "body": {"client_name": "remuda-quickstart", "supported_versions": [{"major": 2, "minor": 0}]}
        }),
    );
    assert_eq!(read_json_frame(&mut stream)["ok"], true);
    write_frame(
        &mut stream,
        &json!({
            "protocol": {"major": 2, "minor": 0},
            "request_id": "quickstart-attach",
            "operation": "AttachSession",
            "body": {"session_id": session_id, "attempt_id": attempt_id, "attach_token": token}
        }),
    );
    let acknowledgement = read_json_frame(&mut stream);
    assert_eq!(
        acknowledgement["ok"], true,
        "Attach must succeed: {acknowledgement}"
    );
    write_length_prefixed(&mut stream, payload);
    write_length_prefixed(&mut stream, &[]);
    let response = read_length_prefixed(&mut stream);
    assert!(read_length_prefixed(&mut stream).is_empty());
    response
}

fn write_frame(stream: &mut UnixStream, value: &Value) {
    let payload = serde_json::to_vec(value).expect("encode demo JSON");
    write_length_prefixed(stream, &payload);
}

fn read_json_frame(stream: &mut UnixStream) -> Value {
    serde_json::from_slice(&read_length_prefixed(stream)).expect("decode demo JSON")
}

fn write_length_prefixed(stream: &mut UnixStream, payload: &[u8]) {
    let length = u32::try_from(payload.len()).expect("demo frame fits in u32");
    stream
        .write_all(&length.to_be_bytes())
        .and_then(|()| stream.write_all(payload))
        .expect("write demo frame");
}

fn read_length_prefixed(stream: &mut UnixStream) -> Vec<u8> {
    let mut prefix = [0_u8; 4];
    stream
        .read_exact(&mut prefix)
        .expect("read demo frame length");
    let length = u32::from_be_bytes(prefix) as usize;
    let mut payload = vec![0_u8; length];
    stream
        .read_exact(&mut payload)
        .expect("read demo frame body");
    payload
}

fn string_field<'a>(value: &'a Value, field: &str) -> &'a str {
    value["body"][field]
        .as_str()
        .unwrap_or_else(|| panic!("response body must contain string field {field}: {value}"))
}
