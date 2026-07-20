use crate::{Daemon, SessionStore, StoreError};
use remuda_core::{FailureClass, OperationResult, Provider, SessionRecord};
use remuda_wire::{MAX_FRAME_BYTES, Request, Response, encode_response, parse_request};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Arc;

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
    if let Some(parent) = socket_path.parent() {
        fs::create_dir_all(parent).map_err(ServerError::Io)?;
    }
    let listener = UnixListener::bind(socket_path).map_err(ServerError::Io)?;
    for incoming in listener.incoming() {
        let stream = incoming.map_err(ServerError::Io)?;
        let daemon = Arc::clone(daemon);
        std::thread::spawn(move || {
            let _ = handle_connection(&daemon, stream);
        });
    }
    Ok(())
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
    let mut request = String::new();
    stream
        .try_clone()?
        .take((MAX_FRAME_BYTES + 1) as u64)
        .read_to_string(&mut request)?;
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
    use crate::{MemoryStore, MockProvider};
    use remuda_wire::{LeaseRequest, encode_request};
    use std::net::Shutdown;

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
}
