use crate::{
    Daemon, SessionStore, StoreError, WorkspaceAccessError, WorkspaceEntryKind, WorkspaceMetadata,
};
use remuda_core::{FailureClass, OperationResult, Provider, SessionRecord};
use remuda_wire::{
    AttachSessionRequest, MAX_FRAME_BYTES, MAX_V2_ATTACH_FRAME_BYTES, Request, Response, V2Request,
    V2WireError, WorkspaceEntryResponse, WorkspaceObjectKind, encode_attach_session_response,
    encode_doctor_response, encode_hello_response, encode_inspect_sessions_response,
    encode_list_workspace_response, encode_read_workspace_response, encode_response,
    encode_start_session_response, encode_stat_workspace_response, encode_stop_session_response,
    encode_v2_error_response, encode_v2_operation_error_response, operation_hint, parse_request,
    parse_v2_request, parse_v2_request_length, request_id_hint,
};
use rustix::process::getuid;
use std::fs;
use std::io::{Error, ErrorKind, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Serves one-request-per-connection messages over a local Unix socket.
///
/// # Errors
///
/// Returns an error if the socket path is unsafe, cannot be bound, or an accepted connection fails.
pub fn serve<P, S>(
    daemon: &Arc<Daemon<P, S>>,
    socket_path: impl AsRef<Path>,
) -> Result<(), ServerError>
where
    P: Provider + 'static,
    S: SessionStore + 'static,
{
    let socket_path = socket_path.as_ref();
    if socket_path.exists() {
        return Err(ServerError::SocketAlreadyExists);
    }
    prepare_socket_parent(socket_path)?;
    let listener = bind_listener(socket_path)?;
    for incoming in listener.incoming() {
        let stream = incoming.map_err(ServerError::Io)?;
        let daemon = Arc::clone(daemon);
        std::thread::spawn(move || {
            let _ = handle_connection(&daemon, stream);
        });
    }
    Ok(())
}

fn prepare_socket_parent(socket_path: &Path) -> Result<(), ServerError> {
    if let Some(parent) = socket_path.parent() {
        fs::create_dir_all(parent).map_err(ServerError::Io)?;
        ensure_owned_directory(parent, current_uid()).map_err(ServerError::Io)?;
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700)).map_err(ServerError::Io)?;
    }
    Ok(())
}

fn current_uid() -> u32 {
    getuid().as_raw()
}

fn ensure_owned_directory(path: &Path, expected_uid: u32) -> std::io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(Error::new(
            ErrorKind::PermissionDenied,
            "socket parent must be a non-symlink directory",
        ));
    }
    if metadata.uid() != expected_uid {
        return Err(Error::new(
            ErrorKind::PermissionDenied,
            "socket parent is not owned by the daemon user",
        ));
    }
    Ok(())
}

fn bind_listener(socket_path: &Path) -> Result<UnixListener, ServerError> {
    let listener = UnixListener::bind(socket_path).map_err(ServerError::Io)?;
    fs::set_permissions(socket_path, fs::Permissions::from_mode(0o600)).map_err(ServerError::Io)?;
    Ok(listener)
}

/// Handles a connection. Kept public to enable transport integration tests without a daemon process.
///
/// # Errors
///
/// Returns an I/O error when the stream cannot be read or written.
pub fn handle_connection<P, S>(daemon: &Daemon<P, S>, mut stream: UnixStream) -> std::io::Result<()>
where
    P: Provider,
    S: SessionStore,
{
    let mut initial = [0_u8; 1];
    if stream.read(&mut initial)? == 0 {
        return Ok(());
    }
    if initial[0] == 0 {
        return handle_v2_connection(daemon, &mut stream, initial[0]);
    }
    handle_v1_connection(daemon, &mut stream, initial[0])
}

fn handle_v1_connection<P, S>(
    daemon: &Daemon<P, S>,
    stream: &mut UnixStream,
    initial: u8,
) -> std::io::Result<()>
where
    P: Provider,
    S: SessionStore,
{
    let mut request = vec![initial];
    stream
        .take(MAX_FRAME_BYTES as u64)
        .read_to_end(&mut request)?;
    let request = String::from_utf8(request)
        .map_err(|_| Error::new(ErrorKind::InvalidData, "non-UTF-8 v1 request"))?;
    let request = request.strip_suffix('\n').unwrap_or(&request);
    let response = match parse_request(request) {
        Ok(Request::Doctor) => Response::Doctor(daemon.doctor()),
        Ok(Request::Ps) => daemon
            .sessions()
            .map_or_else(store_response, Response::Sessions),
        Ok(Request::Lease(lease)) => {
            Response::Lease(daemon.request(&lease.session_spec(), lease.causation_id))
        }
        Ok(Request::Stop { id, causation_id }) => {
            Response::Stop(daemon.stop_and_destroy(&id, causation_id))
        }
        Err(error) => Response::Operation(OperationResult::<SessionRecord>::failure(
            FailureClass::AuthorActionable,
            "wire",
            error.to_string(),
        )),
    };
    stream.write_all(encode_response(&response).as_bytes())?;
    stream.write_all(b"\n")
}

fn handle_v2_connection<P, S>(
    daemon: &Daemon<P, S>,
    stream: &mut UnixStream,
    initial: u8,
) -> std::io::Result<()>
where
    P: Provider,
    S: SessionStore,
{
    let mut prefix = [initial, 0, 0, 0];
    match stream.read_exact(&mut prefix[1..]) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => {
            stream.write_all(&v2_error_frame(
                "unknown",
                "Hello",
                V2WireError::TruncatedFrame,
            )?)?;
            return Ok(());
        }
        Err(error) => return Err(error),
    }
    let first_payload = match read_v2_payload(stream, prefix)? {
        Ok(payload) => payload,
        Err(error) => {
            stream.write_all(&v2_error_frame("unknown", "Hello", error)?)?;
            return Ok(());
        }
    };
    let (hello_response, negotiated) = match parse_v2_request(&first_payload) {
        Ok(V2Request::Hello(request)) => (
            encode_hello_response(&request.request_id).map_err(v2_encoding_error),
            true,
        ),
        Ok(request) => (
            encode_v2_operation_error_response(
                v2_request_id(&request),
                "Hello",
                "author_actionable",
                "hello_required",
                "v2 connections must negotiate Hello before another operation",
            )
            .map_err(v2_encoding_error),
            false,
        ),
        Err(error) => (
            v2_error_frame(&request_id_hint(&first_payload), "Hello", error),
            false,
        ),
    };
    let hello_response = hello_response?;
    stream.write_all(&hello_response)?;
    if !negotiated {
        return Ok(());
    }

    let mut operation_prefix = [0_u8; 4];
    match stream.read_exact(&mut operation_prefix) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => return Ok(()),
        Err(error) => return Err(error),
    }
    let operation_payload = match read_v2_payload(stream, operation_prefix)? {
        Ok(payload) => payload,
        Err(error) => {
            stream.write_all(&v2_error_frame("unknown", "unknown", error)?)?;
            return Ok(());
        }
    };
    let response = match parse_v2_request(&operation_payload) {
        Ok(V2Request::AttachSession(request)) => {
            return handle_v2_attach_connection(daemon, stream, &request);
        }
        Ok(V2Request::Hello(request)) => encode_v2_operation_error_response(
            &request.request_id,
            "Hello",
            "author_actionable",
            "hello_already_negotiated",
            "Hello is only valid as the first v2 control request",
        )
        .map_err(v2_encoding_error),
        Ok(request) => {
            let request_id = v2_request_id(&request).to_owned();
            let operation = v2_operation_name(&request);
            match dispatch_v2_operation(daemon, request) {
                Ok(response) => Ok(response),
                Err(error) => v2_error_frame(&request_id, operation, error),
            }
        }
        Err(error) => v2_error_frame(
            &request_id_hint(&operation_payload),
            &operation_hint(&operation_payload),
            error,
        ),
    }?;
    stream.write_all(&response)
}

fn read_v2_payload(
    stream: &mut UnixStream,
    prefix: [u8; 4],
) -> std::io::Result<Result<Vec<u8>, V2WireError>> {
    let length = match parse_v2_request_length(prefix) {
        Ok(length) => length,
        Err(error) => return Ok(Err(error)),
    };
    let mut payload = vec![0_u8; length];
    match stream.read_exact(&mut payload) {
        Ok(()) => Ok(Ok(payload)),
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => {
            Ok(Err(V2WireError::TruncatedFrame))
        }
        Err(error) => Err(error),
    }
}

fn handle_v2_attach_connection<P, S>(
    daemon: &Daemon<P, S>,
    stream: &mut UnixStream,
    request: &AttachSessionRequest,
) -> std::io::Result<()>
where
    P: Provider,
    S: SessionStore,
{
    let session_id = request.session_id.clone();
    let result = daemon.attach(
        &request.session_id,
        &request.attempt_id,
        &request.attach_token,
        request.request_id.clone(),
    );
    let Some(attachment) = result.value else {
        let response = encode_v2_operation_error_response(
            &request.request_id,
            "AttachSession",
            v2_failure_class(result.failure),
            "attach_rejected",
            &result.evidence,
        )
        .map_err(v2_encoding_error)?;
        return stream.write_all(&response);
    };
    let acknowledgement = encode_attach_session_response(&request.request_id, &attachment.record)
        .map_err(v2_encoding_error)?;
    if let Err(error) = stream.write_all(&acknowledgement) {
        let _ = daemon.stop_and_destroy(&session_id, "attach-ack-write-failed");
        return Err(error);
    }
    let bridge_result =
        bridge_attachment_with_timeout(stream, attachment.stream, daemon.attach_idle_timeout());
    if bridge_result.is_err() {
        let cleanup = daemon.stop_and_destroy(&session_id, "attach-transport-failed");
        if let Some(failure) = cleanup.failure {
            return Err(Error::new(
                ErrorKind::Other,
                format!("attach cleanup failed ({failure:?}): {}", cleanup.evidence),
            ));
        }
    }
    bridge_result
}

fn bridge_attachment_with_timeout(
    client: &UnixStream,
    provider: UnixStream,
    idle_timeout: Option<Duration>,
) -> std::io::Result<()> {
    client.set_read_timeout(idle_timeout)?;
    client.set_write_timeout(idle_timeout)?;
    provider.set_read_timeout(idle_timeout)?;
    provider.set_write_timeout(idle_timeout)?;

    let mut client_reader = client.try_clone()?;
    let mut provider_writer = provider.try_clone()?;
    let client_finished = Arc::new(AtomicBool::new(false));
    let upstream_finished = Arc::clone(&client_finished);
    let upstream = std::thread::spawn(move || {
        let result =
            forward_attach_frames(&mut client_reader, &mut provider_writer, &upstream_finished);
        if result.is_err() {
            let _ = provider_writer.shutdown(std::net::Shutdown::Both);
        }
        result
    });
    let mut client_writer = client.try_clone()?;
    let mut provider_reader = provider;
    let downstream_result =
        forward_provider_bytes(&mut provider_reader, &mut client_writer, &client_finished);
    if downstream_result.is_err() {
        let _ = client.shutdown(std::net::Shutdown::Both);
        let _ = provider_reader.shutdown(std::net::Shutdown::Both);
    }
    let upstream_result = upstream
        .join()
        .map_err(|_| Error::other("attachment upstream forwarding thread panicked"))?;
    upstream_result.and(downstream_result)
}

fn forward_attach_frames(
    client: &mut UnixStream,
    provider: &mut UnixStream,
    client_finished: &AtomicBool,
) -> std::io::Result<()> {
    loop {
        let mut prefix = [0_u8; 4];
        client.read_exact(&mut prefix)?;
        let length = u32::from_be_bytes(prefix) as usize;
        if length == 0 {
            client_finished.store(true, Ordering::Release);
            provider.shutdown(std::net::Shutdown::Write)?;
            return Ok(());
        }
        if length > MAX_V2_ATTACH_FRAME_BYTES {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "attach frame exceeds the negotiated limit",
            ));
        }
        let mut payload = vec![0_u8; length];
        client.read_exact(&mut payload)?;
        provider.write_all(&payload)?;
    }
}

fn forward_provider_bytes(
    provider: &mut UnixStream,
    client: &mut UnixStream,
    client_finished: &AtomicBool,
) -> std::io::Result<()> {
    let mut payload = vec![0_u8; MAX_V2_ATTACH_FRAME_BYTES];
    loop {
        let length = provider.read(&mut payload)?;
        if length == 0 {
            client.write_all(&0_u32.to_be_bytes())?;
            return if client_finished.load(Ordering::Acquire) {
                Ok(())
            } else {
                Err(Error::new(
                    ErrorKind::UnexpectedEof,
                    "provider attachment closed before the client half-close",
                ))
            };
        }
        let length = u32::try_from(length).map_err(|_| {
            Error::new(ErrorKind::InvalidData, "provider attach frame is too large")
        })?;
        client.write_all(&length.to_be_bytes())?;
        client.write_all(&payload[..length as usize])?;
    }
}

fn dispatch_v2_operation<P, S>(
    daemon: &Daemon<P, S>,
    request: V2Request,
) -> Result<Vec<u8>, V2WireError>
where
    P: Provider,
    S: SessionStore,
{
    match request {
        V2Request::Doctor(request) => encode_doctor_response(&request.request_id, &daemon.doctor()),
        V2Request::StartSession(request) => {
            let result = daemon.request(&request.spec, request.request_id.clone());
            match result.value {
                Some(record) => {
                    let token = daemon.take_issued_attach_token(&record.id);
                    encode_start_session_response(&request.request_id, &record, token.as_ref())
                }
                None => encode_v2_operation_error_response(
                    &request.request_id,
                    "StartSession",
                    v2_failure_class(result.failure),
                    v2_operation_error_code("StartSession", result.failure, &result.evidence),
                    &result.evidence,
                ),
            }
        }
        V2Request::AttachSession(_) => unreachable!("AttachSession upgrades the connection"),
        V2Request::StopSession(request) => {
            let result = daemon.stop_and_destroy(&request.session_id, request.request_id.clone());
            match result.value {
                Some(record) => encode_stop_session_response(&request.request_id, &record),
                None => encode_v2_operation_error_response(
                    &request.request_id,
                    "StopSession",
                    v2_failure_class(result.failure),
                    v2_operation_error_code("StopSession", result.failure, &result.evidence),
                    &result.evidence,
                ),
            }
        }
        V2Request::InspectSessions(request) => match daemon.sessions() {
            Ok(records) => encode_inspect_sessions_response(&request.request_id, &records),
            Err(error) => encode_v2_operation_error_response(
                &request.request_id,
                "InspectSessions",
                "transient_infrastructure",
                "inspect_sessions_failed",
                &error.0,
            ),
        },
        V2Request::ListWorkspace(request) => {
            match daemon.list_workspace(&request.session_id, &request.path, request.maximum_entries)
            {
                Ok(entries) => {
                    let entries = entries
                        .into_iter()
                        .map(|entry| WorkspaceEntryResponse {
                            name: entry.name,
                            kind: v2_workspace_kind(entry.metadata.kind),
                            size_bytes: entry.metadata.size_bytes,
                        })
                        .collect::<Vec<_>>();
                    encode_list_workspace_response(&request.request_id, &entries)
                }
                Err(error) => {
                    workspace_operation_error(&request.request_id, "ListWorkspace", error)
                }
            }
        }
        V2Request::StatWorkspace(request) => {
            match daemon.stat_workspace(&request.session_id, &request.path) {
                Ok(metadata) => encode_workspace_metadata_response(&request.request_id, metadata),
                Err(error) => {
                    workspace_operation_error(&request.request_id, "StatWorkspace", error)
                }
            }
        }
        V2Request::ReadWorkspace(request) => {
            match daemon.read_workspace(
                &request.session_id,
                &request.path,
                request.offset,
                request.byte_limit,
            ) {
                Ok(bytes) => {
                    encode_read_workspace_response(&request.request_id, request.offset, &bytes)
                }
                Err(error) => {
                    workspace_operation_error(&request.request_id, "ReadWorkspace", error)
                }
            }
        }
        V2Request::Hello(_) => unreachable!("Hello is handled before dispatch"),
    }
}

fn v2_request_id(request: &V2Request) -> &str {
    match request {
        V2Request::Doctor(request) => &request.request_id,
        V2Request::Hello(request) => &request.request_id,
        V2Request::StartSession(request) => &request.request_id,
        V2Request::AttachSession(request) => &request.request_id,
        V2Request::StopSession(request) => &request.request_id,
        V2Request::InspectSessions(request) => &request.request_id,
        V2Request::ListWorkspace(request) => &request.request_id,
        V2Request::StatWorkspace(request) => &request.request_id,
        V2Request::ReadWorkspace(request) => &request.request_id,
    }
}

fn v2_operation_name(request: &V2Request) -> &'static str {
    match request {
        V2Request::Doctor(_) => "Doctor",
        V2Request::Hello(_) => "Hello",
        V2Request::StartSession(_) => "StartSession",
        V2Request::AttachSession(_) => "AttachSession",
        V2Request::StopSession(_) => "StopSession",
        V2Request::InspectSessions(_) => "InspectSessions",
        V2Request::ListWorkspace(_) => "ListWorkspace",
        V2Request::StatWorkspace(_) => "StatWorkspace",
        V2Request::ReadWorkspace(_) => "ReadWorkspace",
    }
}

fn encode_workspace_metadata_response(
    request_id: &str,
    metadata: WorkspaceMetadata,
) -> Result<Vec<u8>, V2WireError> {
    encode_stat_workspace_response(
        request_id,
        v2_workspace_kind(metadata.kind),
        metadata.size_bytes,
    )
}

fn v2_workspace_kind(kind: WorkspaceEntryKind) -> WorkspaceObjectKind {
    match kind {
        WorkspaceEntryKind::File => WorkspaceObjectKind::File,
        WorkspaceEntryKind::Directory => WorkspaceObjectKind::Directory,
        WorkspaceEntryKind::Other => WorkspaceObjectKind::Other,
    }
}

fn workspace_operation_error(
    request_id: &str,
    operation: &str,
    error: WorkspaceAccessError,
) -> Result<Vec<u8>, V2WireError> {
    if let WorkspaceAccessError::Workspace(error) = error {
        return encode_v2_operation_error_response(
            request_id,
            operation,
            "author_actionable",
            "workspace_access_rejected",
            &error.to_string(),
        );
    }
    let (class, code, evidence) = match error {
        WorkspaceAccessError::SessionNotFound => (
            "author_actionable",
            "workspace_session_not_found",
            "workspace session does not exist",
        ),
        WorkspaceAccessError::WorkspaceNotGranted => (
            "author_actionable",
            "workspace_not_granted",
            "session was not granted a host workspace",
        ),
        WorkspaceAccessError::StoreUnavailable => (
            "transient_infrastructure",
            "workspace_store_unavailable",
            "durable session store could not be read",
        ),
        WorkspaceAccessError::Workspace(_) => unreachable!("workspace errors return above"),
    };
    encode_v2_operation_error_response(request_id, operation, class, code, evidence)
}

fn v2_error_frame(
    request_id: &str,
    operation: &str,
    error: V2WireError,
) -> std::io::Result<Vec<u8>> {
    encode_v2_error_response(request_id, operation, error).map_err(v2_encoding_error)
}

fn v2_encoding_error(error: V2WireError) -> std::io::Error {
    Error::new(ErrorKind::InvalidData, error.evidence())
}

fn v2_failure_class(failure: Option<FailureClass>) -> &'static str {
    match failure {
        Some(FailureClass::AuthorActionable) => "author_actionable",
        Some(FailureClass::TransientInfrastructure) | None => "transient_infrastructure",
        Some(FailureClass::CapabilityUnsatisfiable) => "capability_unsatisfiable",
        Some(FailureClass::CapacityBusy) => "capacity_busy",
    }
}

fn v2_operation_error_code(
    operation: &str,
    failure: Option<FailureClass>,
    evidence: &str,
) -> &'static str {
    if failure == Some(FailureClass::CapacityBusy) {
        "capacity_busy"
    } else if operation == "StartSession"
        && evidence.starts_with("idempotency key is already bound")
    {
        "idempotency_conflict"
    } else if operation == "StartSession" && evidence.starts_with("bootstrap payload expired") {
        "bootstrap_expired"
    } else {
        "operation_failed"
    }
}

fn store_response(error: StoreError) -> Response {
    Response::Operation(OperationResult::<SessionRecord>::failure(
        FailureClass::TransientInfrastructure,
        "store",
        error.0,
    ))
}

/// Error from Unix socket server startup or accept loop.
#[derive(Debug)]
pub enum ServerError {
    /// Socket path already exists and is never deleted implicitly.
    SocketAlreadyExists,
    /// Underlying operating-system error.
    Io(std::io::Error),
}

impl std::fmt::Display for ServerError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SocketAlreadyExists => {
                formatter.write_str("refusing to replace existing Unix socket path")
            }
            Self::Io(error) => write!(formatter, "Unix socket server I/O error: {error}"),
        }
    }
}

impl std::error::Error for ServerError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MemoryStore, MockProvider, SessionStore};
    use remuda_core::{AttachToken, AttemptId, FailureClass, SessionId, SessionPhase};
    use remuda_wire::{LeaseRequest, encode_request};
    use std::net::Shutdown;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::PathBuf;
    use std::time::Instant;

    fn temporary_socket_path() -> PathBuf {
        let directory = PathBuf::from("/tmp").join(format!("rs-{}", remuda_core::SessionId::new()));
        fs::create_dir(&directory).expect("create test directory");
        directory.join("remudad.sock")
    }

    #[test]
    fn connection_creates_a_session() {
        let daemon = Arc::new(Daemon::new(
            MockProvider::default(),
            MemoryStore::default(),
            2,
        ));
        let (mut client, server) = UnixStream::pair().expect("socket pair");
        let handler = Arc::clone(&daemon);
        let thread = std::thread::spawn(move || handle_connection(&handler, server));
        let request = Request::Lease(LeaseRequest {
            image_digest: "ghcr.io/example/macos@sha256:abc123".into(),
            xcode: "16.4".into(),
            simulator: "ios-18".into(),
            causation_id: "transport-test".into(),
        });
        client
            .write_all(format!("{}\n", encode_request(&request)).as_bytes())
            .expect("request write");
        client.shutdown(Shutdown::Write).expect("request EOF");
        let mut response = String::new();
        client.read_to_string(&mut response).expect("response read");
        thread
            .join()
            .expect("handler thread")
            .expect("handler success");
        assert!(response.contains("OK\tSESSION"));
        assert!(response.ends_with("END\n"));
    }

    #[test]
    fn capacity_busy_has_a_stable_operation_error_code() {
        assert_eq!(
            v2_operation_error_code(
                "StartSession",
                Some(FailureClass::CapacityBusy),
                "host-local session capacity is exhausted"
            ),
            "capacity_busy"
        );
        assert_eq!(
            v2_operation_error_code("StartSession", None, "unknown failure"),
            "operation_failed"
        );
    }

    #[test]
    fn oversized_inspection_response_becomes_a_typed_v2_error() {
        let store = MemoryStore::default();
        for index in 0..512 {
            store
                .insert(SessionRecord {
                    id: SessionId::new(),
                    attempt_id: AttemptId::new(),
                    idempotency_key: format!("idem-response-limit-{index}"),
                    request_fingerprint: format!("response-limit-{index}"),
                    phase: SessionPhase::Booting,
                    provider_resource_id: Some("r".repeat(1024)),
                    guest_cwd: None,
                    workspace_root: None,
                    attach_token_hash: AttachToken::from_random_bytes([9; 32]).verifier(),
                    bootstrap: None,
                    durable_launch: None,
                    causation_id: "response-limit-test".into(),
                })
                .expect("seed durable record");
        }
        let daemon = Arc::new(Daemon::new(MockProvider::default(), store, 1024));
        let (mut client, server) = UnixStream::pair().expect("socket pair");
        let handler = Arc::clone(&daemon);
        let thread = std::thread::spawn(move || handle_connection(&handler, server));

        write_v2_frame(
            &mut client,
            r#"{"protocol":{"major":2,"minor":0},"request_id":"req-hello","operation":"Hello","body":{"client_name":"server-test","supported_versions":[{"major":2,"minor":0}]}}"#,
        );
        assert!(read_v2_frame(&mut client).contains(r#""ok":true"#));
        write_v2_frame(
            &mut client,
            r#"{"protocol":{"major":2,"minor":0},"request_id":"req-inspect-large","operation":"InspectSessions","body":{}}"#,
        );
        client.shutdown(Shutdown::Write).expect("request EOF");
        let response = read_v2_frame(&mut client);

        thread
            .join()
            .expect("handler thread")
            .expect("handler success");
        assert!(response.contains(r#""ok":false"#));
        assert!(response.contains(r#""operation":"InspectSessions""#));
        assert!(response.contains(r#""code":"response_too_large""#));
    }

    #[test]
    fn attach_bridge_rejects_a_provider_close_before_the_client_half_close() {
        let (client, _client_peer) = UnixStream::pair().expect("client socket pair");
        let (provider, provider_peer) = UnixStream::pair().expect("provider socket pair");
        drop(provider_peer);

        assert!(
            bridge_attachment_with_timeout(&client, provider, Some(Duration::from_millis(50)))
                .is_err()
        );
    }

    #[test]
    fn attach_bridge_times_out_when_neither_side_makes_progress() {
        let (client, _client_peer) = UnixStream::pair().expect("client socket pair");
        let (provider, _provider_peer) = UnixStream::pair().expect("provider socket pair");

        assert!(
            bridge_attachment_with_timeout(&client, provider, Some(Duration::from_millis(50)))
                .is_err()
        );
    }

    #[test]
    fn attach_bridge_without_idle_timeout_allows_a_silent_stream_to_continue() {
        let (client, mut client_peer) = UnixStream::pair().expect("client socket pair");
        let (provider, mut provider_peer) = UnixStream::pair().expect("provider socket pair");
        let started = Instant::now();
        let bridge =
            std::thread::spawn(move || bridge_attachment_with_timeout(&client, provider, None));

        std::thread::sleep(Duration::from_millis(100));
        provider_peer
            .write_all(b"healthy")
            .expect("provider payload");
        let mut prefix = [0_u8; 4];
        client_peer
            .read_exact(&mut prefix)
            .expect("client frame prefix");
        assert_eq!(u32::from_be_bytes(prefix), 7);
        let mut payload = [0_u8; 7];
        client_peer
            .read_exact(&mut payload)
            .expect("client frame payload");
        assert_eq!(&payload, b"healthy");

        client_peer
            .write_all(&0_u32.to_be_bytes())
            .expect("client half-close frame");
        client_peer
            .shutdown(Shutdown::Write)
            .expect("client write shutdown");
        let mut provider_eof = [0_u8; 1];
        assert_eq!(
            provider_peer
                .read(&mut provider_eof)
                .expect("provider half-close"),
            0
        );
        drop(provider_peer);

        let result = bridge.join().expect("bridge thread");
        assert!(result.is_ok(), "bridge result: {result:?}");
        assert!(started.elapsed() >= Duration::from_millis(100));
    }

    #[test]
    fn bound_socket_is_owner_only() {
        let socket = temporary_socket_path();
        let directory = socket.parent().expect("socket has parent").to_owned();
        prepare_socket_parent(&socket).expect("secure socket parent");
        let listener = bind_listener(&socket).expect("bind secure socket");

        assert_eq!(
            fs::metadata(&directory)
                .expect("read socket parent metadata")
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(&socket)
                .expect("read socket metadata")
                .permissions()
                .mode()
                & 0o777,
            0o600
        );

        drop(listener);
        fs::remove_dir_all(directory).expect("remove test directory");
    }

    #[test]
    fn socket_parent_owner_check_rejects_an_unexpected_uid_without_binding() {
        let socket = temporary_socket_path();
        let directory = socket.parent().expect("socket has parent").to_owned();
        let actual_uid = fs::metadata(&directory)
            .expect("read socket parent metadata")
            .uid();
        let unexpected_uid = actual_uid.wrapping_add(1);

        let error = ensure_owned_directory(&directory, unexpected_uid)
            .expect_err("different owner must be rejected");

        assert_eq!(error.kind(), ErrorKind::PermissionDenied);
        assert_eq!(
            error.to_string(),
            "socket parent is not owned by the daemon user"
        );
        assert!(!socket.exists());
        fs::remove_dir_all(directory).expect("remove test directory");
    }

    #[test]
    fn socket_parent_symlink_is_rejected_before_binding() {
        let target_socket = temporary_socket_path();
        let target = target_socket
            .parent()
            .expect("socket has parent")
            .to_owned();
        let link = target.with_file_name(format!("socket-parent-link-{}", SessionId::new()));
        symlink(&target, &link).expect("create socket parent symlink");
        let socket = link.join("remudad.sock");

        let error = prepare_socket_parent(&socket).expect_err("symlink parent must fail");

        assert!(
            matches!(error, ServerError::Io(ref error) if error.kind() == ErrorKind::PermissionDenied)
        );
        assert!(!socket.exists());
        fs::remove_file(link).expect("remove socket parent symlink");
        fs::remove_dir_all(target).expect("remove target directory");
    }

    fn write_v2_frame(stream: &mut UnixStream, json: &str) {
        let length = u32::try_from(json.len()).expect("test JSON fits in frame");
        stream
            .write_all(&length.to_be_bytes())
            .and_then(|()| stream.write_all(json.as_bytes()))
            .expect("write v2 request frame");
    }

    fn read_v2_frame(stream: &mut UnixStream) -> String {
        let mut prefix = [0_u8; 4];
        stream
            .read_exact(&mut prefix)
            .expect("read response prefix");
        let mut payload = vec![0_u8; u32::from_be_bytes(prefix) as usize];
        stream
            .read_exact(&mut payload)
            .expect("read response payload");
        String::from_utf8(payload).expect("response is UTF-8")
    }
}
