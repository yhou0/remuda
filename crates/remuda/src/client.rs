use remuda_wire::{
    MAX_FRAME_BYTES, MAX_V2_ATTACH_FRAME_BYTES, MAX_V2_CONTROL_REQUEST_BYTES,
    MAX_V2_CONTROL_RESPONSE_BYTES, Request, encode_request,
};
use serde_json::{Value, json};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::thread;

/// Sends one request over a Unix socket and prints the daemon's line response.
pub fn call(socket: &Path, request: &Request) -> Result<(), String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|error| format!("cannot connect to {}: {error}", socket.display()))?;
    stream
        .write_all(encode_request(request).as_bytes())
        .map_err(|error| io_error(&error))?;
    stream.write_all(b"\n").map_err(|error| io_error(&error))?;
    stream
        .shutdown(std::net::Shutdown::Write)
        .map_err(|error| io_error(&error))?;
    let mut response = String::new();
    stream
        .take((MAX_FRAME_BYTES * 8) as u64)
        .read_to_string(&mut response)
        .map_err(|error| io_error(&error))?;
    print_response(&response)
}

/// Negotiates v2 then sends one operation over the same Unix socket connection.
pub fn call_v2(
    socket: &Path,
    request_id: &str,
    operation: &str,
    body: &Value,
) -> Result<(), String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|error| format!("cannot connect to {}: {error}", socket.display()))?;
    negotiate_v2(&mut stream)?;
    write_v2_request(&mut stream, request_id, operation, body)?;
    stream
        .shutdown(std::net::Shutdown::Write)
        .map_err(|error| io_error(&error))?;
    let response = read_v2_response(&mut stream)?;
    validate_v2_response(&response, request_id)?;
    print_v2_response(&response)?;
    if response.get("ok").and_then(Value::as_bool) == Some(false) {
        return Err(v2_operation_failure(operation, &response));
    }
    Ok(())
}

/// Authenticates and forwards raw `AttachSession` frames between the terminal and the daemon.
///
/// The client deliberately treats the workload bytes as opaque. It sends one length-prefixed
/// frame for each stdin chunk and writes provider frames directly to stdout; workload protocol,
/// approval, and retry policy remain with the caller.
pub fn attach(
    socket: &Path,
    request_id: &str,
    session_id: &str,
    attempt_id: &str,
    attach_token: &str,
) -> Result<(), String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|error| format!("cannot connect to {}: {error}", socket.display()))?;
    negotiate_v2(&mut stream)?;
    write_v2_request(
        &mut stream,
        request_id,
        "AttachSession",
        &json!({
            "session_id": session_id,
            "attempt_id": attempt_id,
            "attach_token": attach_token,
        }),
    )?;
    let response = read_v2_response(&mut stream)?;
    validate_v2_response(&response, request_id)?;
    if response.get("ok").and_then(Value::as_bool) != Some(true) {
        print_v2_response(&response)?;
        return Err(v2_operation_failure("AttachSession", &response));
    }
    eprintln!("AttachSession ready for {session_id}");

    let mut input_stream = stream
        .try_clone()
        .map_err(|error| format!("clone AttachSession stream: {error}"))?;
    let input_forwarder = thread::spawn(move || forward_stdin(&mut input_stream));

    let mut stdout = io::stdout().lock();
    loop {
        let Some(payload) = read_attach_frame(&mut stream)? else {
            break;
        };
        stdout
            .write_all(&payload)
            .map_err(|error| io_error(&error))?;
        stdout.flush().map_err(|error| io_error(&error))?;
    }

    // If the provider closes first, stdin may still be a terminal read. Dropping the detached
    // worker lets the process exit without turning provider closure into an infinite wait.
    if input_forwarder.is_finished() {
        input_forwarder
            .join()
            .map_err(|_| "stdin AttachSession forwarder panicked".to_owned())??;
    }
    Ok(())
}

fn forward_stdin(stream: &mut UnixStream) -> Result<(), String> {
    let stdin = io::stdin();
    let mut stdin = stdin.lock();
    forward_input(&mut stdin, stream)
}

fn forward_input<R: Read>(input: &mut R, stream: &mut UnixStream) -> Result<(), String> {
    let mut payload = vec![0_u8; MAX_V2_ATTACH_FRAME_BYTES];
    loop {
        let length = input.read(&mut payload).map_err(|error| io_error(&error))?;
        if length == 0 {
            write_attach_frame(stream, &[])?;
            stream
                .shutdown(std::net::Shutdown::Write)
                .map_err(|error| io_error(&error))?;
            return Ok(());
        }
        write_attach_frame(stream, &payload[..length])?;
    }
}

fn write_attach_frame(stream: &mut UnixStream, payload: &[u8]) -> Result<(), String> {
    if payload.len() > MAX_V2_ATTACH_FRAME_BYTES {
        return Err("AttachSession payload exceeds the negotiated frame limit".into());
    }
    let length = u32::try_from(payload.len()).map_err(|_| "AttachSession frame is too large")?;
    stream
        .write_all(&length.to_be_bytes())
        .and_then(|()| stream.write_all(payload))
        .map_err(|error| io_error(&error))
}

fn read_attach_frame(stream: &mut UnixStream) -> Result<Option<Vec<u8>>, String> {
    let mut prefix = [0_u8; 4];
    stream
        .read_exact(&mut prefix)
        .map_err(|error| format!("read AttachSession frame length: {error}"))?;
    let length = u32::from_be_bytes(prefix) as usize;
    if length == 0 {
        return Ok(None);
    }
    if length > MAX_V2_ATTACH_FRAME_BYTES {
        return Err(format!(
            "daemon declared AttachSession frame length {length}; limit is {MAX_V2_ATTACH_FRAME_BYTES}"
        ));
    }
    let mut payload = vec![0_u8; length];
    stream
        .read_exact(&mut payload)
        .map_err(|error| format!("read AttachSession frame body: {error}"))?;
    Ok(Some(payload))
}

/// Sends only the Hello negotiation request to a v2 daemon.
pub fn call_v2_hello(socket: &Path) -> Result<(), String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|error| format!("cannot connect to {}: {error}", socket.display()))?;
    write_v2_request(
        &mut stream,
        "cli-hello",
        "Hello",
        &json!({
            "client_name": "remuda-cli",
            "supported_versions": [{"major": 2, "minor": 0}],
        }),
    )?;
    stream
        .shutdown(std::net::Shutdown::Write)
        .map_err(|error| io_error(&error))?;
    let response = read_v2_response(&mut stream)?;
    validate_v2_response(&response, "cli-hello")?;
    print_v2_response(&response)
}

fn negotiate_v2(stream: &mut UnixStream) -> Result<(), String> {
    write_v2_request(
        stream,
        "cli-hello",
        "Hello",
        &json!({
            "client_name": "remuda-cli",
            "supported_versions": [{"major": 2, "minor": 0}],
        }),
    )?;
    let response = read_v2_response(stream)?;
    validate_v2_response(&response, "cli-hello")?;
    if response.get("ok").and_then(Value::as_bool) != Some(true) {
        return Err(format!(
            "v2 Hello negotiation failed: {}",
            pretty_json(&response)?
        ));
    }
    Ok(())
}

fn validate_v2_response(response: &Value, expected_request_id: &str) -> Result<(), String> {
    let version = response.get("protocol");
    if version
        .and_then(|value| value.get("major"))
        .and_then(Value::as_u64)
        != Some(2)
        || version
            .and_then(|value| value.get("minor"))
            .and_then(Value::as_u64)
            != Some(0)
    {
        return Err("daemon returned an incompatible v2 response version".into());
    }
    match response.get("request_id").and_then(Value::as_str) {
        Some(request_id) if request_id == expected_request_id => {}
        Some(request_id) => {
            return Err(format!(
                "daemon returned unexpected v2 response request_id {request_id}"
            ));
        }
        None => return Err("daemon omitted the v2 response request_id".into()),
    }
    if response.get("ok").and_then(Value::as_bool).is_none() {
        return Err("daemon omitted the v2 response success flag".into());
    }
    Ok(())
}

fn write_v2_request(
    stream: &mut UnixStream,
    request_id: &str,
    operation: &str,
    body: &Value,
) -> Result<(), String> {
    let payload = serde_json::to_vec(&json!({
        "protocol": {"major": 2, "minor": 0},
        "request_id": request_id,
        "operation": operation,
        "body": body,
    }))
    .map_err(|error| format!("encode v2 request: {error}"))?;
    if payload.is_empty() || payload.len() > MAX_V2_CONTROL_REQUEST_BYTES {
        return Err(format!(
            "v2 request must contain at most {MAX_V2_CONTROL_REQUEST_BYTES} bytes"
        ));
    }
    let length = u32::try_from(payload.len()).map_err(|_| "v2 request is too large")?;
    stream
        .write_all(&length.to_be_bytes())
        .and_then(|()| stream.write_all(&payload))
        .map_err(|error| io_error(&error))
}

fn read_v2_response(stream: &mut UnixStream) -> Result<Value, String> {
    let mut prefix = [0_u8; 4];
    stream
        .read_exact(&mut prefix)
        .map_err(|error| format!("read v2 response length: {error}"))?;
    let length = u32::from_be_bytes(prefix) as usize;
    if length == 0 || length > MAX_V2_CONTROL_RESPONSE_BYTES {
        return Err(format!(
            "daemon declared invalid v2 response length {length}; limit is {MAX_V2_CONTROL_RESPONSE_BYTES}"
        ));
    }
    let mut payload = vec![0_u8; length];
    stream
        .read_exact(&mut payload)
        .map_err(|error| format!("read v2 response body: {error}"))?;
    serde_json::from_slice(&payload).map_err(|error| format!("decode v2 response JSON: {error}"))
}

fn print_v2_response(response: &Value) -> Result<(), String> {
    println!("{}", pretty_json(response)?);
    Ok(())
}

fn pretty_json(value: &Value) -> Result<String, String> {
    serde_json::to_string_pretty(value).map_err(|error| format!("format v2 response JSON: {error}"))
}

fn v2_operation_failure(operation: &str, response: &Value) -> String {
    let error = response.get("error").and_then(Value::as_object);
    let code = error
        .and_then(|error| error.get("code"))
        .and_then(Value::as_str)
        .unwrap_or("unknown_error");
    let evidence = error
        .and_then(|error| error.get("evidence"))
        .and_then(Value::as_str)
        .unwrap_or("daemon returned an unsuccessful v2 response without typed evidence");
    format!("v2 {operation} failed: {code}: {evidence}")
}

fn print_response(response: &str) -> Result<(), String> {
    let lines: Vec<_> = response.lines().collect();
    if lines.last() != Some(&"END") {
        return Err("daemon sent an incomplete response".into());
    }
    for line in &lines[..lines.len() - 1] {
        if let Some(error) = line.strip_prefix("ERR\t") {
            eprintln!("error: {}", error.replace('\t', " | "));
            continue;
        }
        println!(
            "{}",
            line.strip_prefix("OK\t")
                .unwrap_or(line)
                .replace('\t', " | ")
        );
    }
    Ok(())
}

fn io_error(error: &std::io::Error) -> String {
    format!("Unix socket I/O error: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;

    static SEQUENCE: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn v2_client_negotiates_hello_before_its_operation() {
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!(
            "remuda-client-test-{}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&directory).expect("create test directory");
        let socket = directory.join("remudad.sock");
        let listener = UnixListener::bind(&socket).expect("bind test socket");

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept test client");
            assert!(read_frame(&mut stream).contains(r#""operation":"Hello""#));
            stream
                .write_all(&frame(
                    r#"{"protocol":{"major":2,"minor":0},"request_id":"cli-hello","ok":true,"body":{}}"#,
                ))
                .expect("write Hello response");
            assert!(read_frame(&mut stream).contains(r#""operation":"Doctor""#));
            stream
                .write_all(&frame(
                    r#"{"protocol":{"major":2,"minor":0},"request_id":"req-doctor","ok":true,"body":{"checks":[]}}"#,
                ))
                .expect("write Doctor response");
        });

        call_v2(&socket, "req-doctor", "Doctor", &json!({})).expect("v2 Doctor call");
        server.join().expect("server completed");
        fs::remove_dir_all(directory).expect("remove test directory");
    }

    #[test]
    fn attach_frame_helpers_round_trip_opaque_bytes_and_half_close() {
        let (mut writer, mut reader) = UnixStream::pair().expect("socket pair");
        let payload = b"opaque workload bytes";
        write_attach_frame(&mut writer, payload).expect("write attach frame");
        write_attach_frame(&mut writer, &[]).expect("write attach half-close");

        assert_eq!(
            read_attach_frame(&mut reader).expect("read payload"),
            Some(payload.to_vec())
        );
        assert_eq!(
            read_attach_frame(&mut reader).expect("read half-close"),
            None
        );
    }

    #[test]
    fn attach_frame_helpers_reject_oversized_payloads() {
        let (mut writer, _reader) = UnixStream::pair().expect("socket pair");
        let payload = vec![0_u8; MAX_V2_ATTACH_FRAME_BYTES + 1];
        assert!(write_attach_frame(&mut writer, &payload).is_err());
    }

    #[test]
    fn attach_stdin_forwarder_splits_input_into_bounded_frames() {
        let (writer, mut reader) = UnixStream::pair().expect("socket pair");
        let input = vec![b'x'; MAX_V2_ATTACH_FRAME_BYTES + 1];
        let forwarder = thread::spawn(move || {
            let mut writer = writer;
            forward_input(&mut &input[..], &mut writer)
        });

        let first = read_attach_frame(&mut reader)
            .expect("read first frame")
            .expect("first frame payload");
        let second = read_attach_frame(&mut reader)
            .expect("read second frame")
            .expect("second frame payload");
        assert_eq!(first.len(), MAX_V2_ATTACH_FRAME_BYTES);
        assert_eq!(second, vec![b'x']);
        assert_eq!(
            read_attach_frame(&mut reader).expect("read half-close"),
            None
        );
        forwarder
            .join()
            .expect("forwarder thread")
            .expect("forward stdin bytes");
    }

    #[test]
    fn v2_client_starts_a_durable_attempt_through_the_real_daemon_handler() {
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!(
            "remuda-client-daemon-test-{}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&directory).expect("create test directory");
        let socket = directory.join("remudad.sock");
        let listener = UnixListener::bind(&socket).expect("bind test socket");
        let daemon = Arc::new(remudad::Daemon::new(
            remudad::MockProvider::default(),
            remudad::MemoryStore::default(),
            1,
        ));
        let handler = Arc::clone(&daemon);
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept test client");
            remudad::handle_connection(&handler, stream).expect("handle client");
        });

        call_v2(
            &socket,
            "req-start",
            "StartSession",
            &json!({
                "attempt_id": "att-client-e2e",
                "idempotency_key": "idem-client-e2e",
                "image": {
                    "reference": "ghcr.io/example/macos",
                    "digest": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                },
                "required_capabilities": {
                    "os": "darwin",
                    "xcode": "16.4",
                    "simulator": "ios-18",
                },
            }),
        )
        .expect("v2 StartSession call");

        server.join().expect("server completed");
        let sessions = daemon.sessions().expect("inspect durable session");
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].attempt_id.as_str(), "att-client-e2e");
        assert_eq!(sessions[0].phase.as_str(), "booting");
        fs::remove_dir_all(directory).expect("remove test directory");
    }

    #[test]
    fn v2_client_rejects_a_hello_response_for_another_request() {
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!(
            "remuda-client-correlation-test-{}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&directory).expect("create test directory");
        let socket = directory.join("remudad.sock");
        let listener = UnixListener::bind(&socket).expect("bind test socket");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept test client");
            assert!(read_frame(&mut stream).contains(r#""operation":"Hello""#));
            stream
                .write_all(&frame(
                    r#"{"protocol":{"major":2,"minor":0},"request_id":"wrong-request","ok":true,"body":{}}"#,
                ))
                .expect("write mismatched Hello response");
        });

        let error = call_v2(&socket, "req-doctor", "Doctor", &json!({}))
            .expect_err("mismatched Hello response must be rejected");

        server.join().expect("server completed");
        assert!(error.contains("unexpected v2 response request_id"));
        fs::remove_dir_all(directory).expect("remove test directory");
    }

    #[test]
    fn v2_client_turns_a_typed_operation_error_into_a_failure() {
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!("rco-{}-{sequence}", std::process::id()));
        fs::create_dir(&directory).expect("create test directory");
        let socket = directory.join("remudad.sock");
        let listener = UnixListener::bind(&socket).expect("bind test socket");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept test client");
            assert!(read_frame(&mut stream).contains(r#""operation":"Hello""#));
            stream
                .write_all(&frame(
                    r#"{"protocol":{"major":2,"minor":0},"request_id":"cli-hello","ok":true,"body":{}}"#,
                ))
                .expect("write Hello response");
            assert!(read_frame(&mut stream).contains(r#""operation":"Doctor""#));
            stream
                .write_all(&frame(
                    r#"{"protocol":{"major":2,"minor":0},"request_id":"req-doctor-error","ok":false,"body":null,"error":{"code":"capacity_busy","evidence":"host-local session capacity is exhausted"}}"#,
                ))
                .expect("write typed operation error");
        });

        let error = call_v2(&socket, "req-doctor-error", "Doctor", &json!({}))
            .expect_err("typed v2 operation error must fail the client call");

        server.join().expect("server completed");
        assert_eq!(
            error,
            "v2 Doctor failed: capacity_busy: host-local session capacity is exhausted"
        );
        fs::remove_dir_all(directory).expect("remove test directory");
    }

    fn frame(json: &str) -> Vec<u8> {
        let length = u32::try_from(json.len()).expect("response fits test frame");
        let mut framed = Vec::with_capacity(4 + json.len());
        framed.extend_from_slice(&length.to_be_bytes());
        framed.extend_from_slice(json.as_bytes());
        framed
    }

    fn read_frame(stream: &mut std::os::unix::net::UnixStream) -> String {
        let mut prefix = [0_u8; 4];
        stream.read_exact(&mut prefix).expect("read frame prefix");
        let mut payload = vec![0_u8; u32::from_be_bytes(prefix) as usize];
        stream.read_exact(&mut payload).expect("read frame payload");
        String::from_utf8(payload).expect("frame is UTF-8")
    }
}
