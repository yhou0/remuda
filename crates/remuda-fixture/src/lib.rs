//! Deterministic, network-free workload behavior for Remuda relay and image tests.

#![forbid(unsafe_code)]

use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// Largest fixture request or response payload, excluding its four-byte frame prefix.
pub const MAX_FIXTURE_FRAME_BYTES: usize = 64 * 1024;
/// Largest silent interval accepted by the fixture.
pub const MAX_SILENCE_MILLISECONDS: u64 = 10_000;

/// One deterministic action requested by a validated fixture frame.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FixtureAction {
    /// Write this response immediately.
    Respond(Vec<u8>),
    /// Write a response, then remain healthy and silent for the bounded duration.
    RespondThenSleep(Vec<u8>, Duration),
    /// Write a response, then exit with the supplied deterministic status.
    RespondThenExit(Vec<u8>, i32),
}

/// A non-secret, stable-per-process fixture identity and optional workspace authority.
#[derive(Clone, Debug)]
pub struct Fixture {
    nonce: String,
    session_id: String,
    attempt_id: String,
    workspace_root: Option<PathBuf>,
}

impl Fixture {
    /// Creates a fixture with explicit non-secret identity facts and an optional workspace root.
    ///
    /// # Errors
    ///
    /// Rejects an absent, symlinked, or non-directory workspace root.
    pub fn new(
        nonce: String,
        session_id: String,
        attempt_id: String,
        workspace_root: Option<PathBuf>,
    ) -> Result<Self, FixtureError> {
        if nonce.is_empty() || nonce.len() > 128 || session_id.len() > 128 || attempt_id.len() > 128
        {
            return Err(FixtureError::InvalidIdentity);
        }
        let workspace_root = workspace_root.map(validate_workspace_root).transpose()?;
        Ok(Self {
            nonce,
            session_id,
            attempt_id,
            workspace_root,
        })
    }

    /// Returns this child lifetime's non-secret nonce.
    #[must_use]
    pub fn nonce(&self) -> &str {
        &self.nonce
    }

    /// Handles exactly one decoded request payload without reading or writing transport bytes.
    ///
    /// The protocol is ASCII command bytes, with NUL separating opaque fields:
    /// `PING`; `ECHO\0<bytes>`; `WRITE\0<relative-path>\0<bytes>`; `IDENTITY`;
    /// `SILENCE\0<milliseconds>`; and `EXIT\0<status>`.
    ///
    /// # Errors
    ///
    /// Rejects unknown commands, malformed fields, unsafe workspace access, and values outside
    /// the fixture's declared silence/exit bounds.
    pub fn handle(&self, request: &[u8]) -> Result<FixtureAction, FixtureError> {
        if request == b"PING" {
            return Ok(FixtureAction::Respond(
                format!("PONG\0{}", self.nonce).into_bytes(),
            ));
        }
        if let Some(bytes) = request.strip_prefix(b"ECHO\0") {
            return Ok(FixtureAction::Respond(bytes.to_vec()));
        }
        if request == b"IDENTITY" {
            return Ok(FixtureAction::Respond(
                format!("IDENTITY\0{}\0{}", self.session_id, self.attempt_id).into_bytes(),
            ));
        }
        if let Some(milliseconds) = request.strip_prefix(b"SILENCE\0") {
            let milliseconds = parse_decimal(milliseconds)?;
            if milliseconds > MAX_SILENCE_MILLISECONDS {
                return Err(FixtureError::InvalidSilence);
            }
            return Ok(FixtureAction::RespondThenSleep(
                b"SILENCE_OK".to_vec(),
                Duration::from_millis(milliseconds),
            ));
        }
        if let Some(status) = request.strip_prefix(b"EXIT\0") {
            let status = parse_exit_status(status)?;
            if !(0..=255).contains(&status) {
                return Err(FixtureError::InvalidExitStatus);
            }
            return Ok(FixtureAction::RespondThenExit(
                format!("EXIT_OK\0{status}").into_bytes(),
                status,
            ));
        }
        if let Some(write) = request.strip_prefix(b"WRITE\0") {
            return self.write_workspace(write);
        }
        Err(FixtureError::UnknownCommand)
    }

    fn write_workspace(&self, request: &[u8]) -> Result<FixtureAction, FixtureError> {
        let (relative, bytes) =
            split_once_byte(request, b'\0').ok_or(FixtureError::InvalidWrite)?;
        let relative = std::str::from_utf8(relative).map_err(|_| FixtureError::InvalidWrite)?;
        let root = self
            .workspace_root
            .as_ref()
            .ok_or(FixtureError::WorkspaceUnavailable)?;
        let target = resolve_write_target(root, relative)?;
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&target)
            .map_err(|_| FixtureError::WorkspaceUnavailable)?;
        file.write_all(bytes)
            .map_err(|_| FixtureError::WorkspaceUnavailable)?;
        file.sync_all()
            .map_err(|_| FixtureError::WorkspaceUnavailable)?;
        let digest = format!("{:x}", Sha256::digest(bytes));
        Ok(FixtureAction::Respond(
            format!("WRITE_OK\0{digest}").into_bytes(),
        ))
    }
}

/// Errors exposed only as bounded, non-secret fixture protocol failures.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FixtureError {
    /// The configured non-secret identity is malformed.
    InvalidIdentity,
    /// The framed request does not name a supported command.
    UnknownCommand,
    /// The write command has an invalid field boundary or non-UTF-8 path.
    InvalidWrite,
    /// The requested workspace is absent or unsafe.
    WorkspaceUnavailable,
    /// The requested relative path could escape or traverse an unsafe workspace entry.
    UnsafeWorkspacePath,
    /// The requested silent duration is not a bounded decimal number.
    InvalidSilence,
    /// The requested exit status is not a bounded decimal process status.
    InvalidExitStatus,
    /// A framed payload is empty, truncated, or exceeds the fixed bound.
    InvalidFrame,
}

impl FixtureError {
    /// Stable non-secret error code suitable for fixture diagnostics.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidIdentity => "invalid_identity",
            Self::UnknownCommand => "unknown_command",
            Self::InvalidWrite => "invalid_write",
            Self::WorkspaceUnavailable => "workspace_unavailable",
            Self::UnsafeWorkspacePath => "unsafe_workspace_path",
            Self::InvalidSilence => "invalid_silence",
            Self::InvalidExitStatus => "invalid_exit_status",
            Self::InvalidFrame => "invalid_frame",
        }
    }
}

impl std::fmt::Display for FixtureError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for FixtureError {}

/// Reads one bounded four-byte big-endian fixture frame.
///
/// # Errors
///
/// Returns `Ok(None)` only at a clean frame boundary EOF.
pub fn read_frame(reader: &mut impl Read) -> Result<Option<Vec<u8>>, FixtureError> {
    let mut prefix = [0_u8; 4];
    match reader.read(&mut prefix[..1]) {
        Ok(0) => return Ok(None),
        Ok(1) => reader
            .read_exact(&mut prefix[1..])
            .map_err(|_| FixtureError::InvalidFrame)?,
        Ok(_) => unreachable!("single-byte read cannot exceed its buffer"),
        Err(_) => return Err(FixtureError::InvalidFrame),
    }
    let length = u32::from_be_bytes(prefix) as usize;
    if length == 0 || length > MAX_FIXTURE_FRAME_BYTES {
        return Err(FixtureError::InvalidFrame);
    }
    let mut payload = vec![0_u8; length];
    reader
        .read_exact(&mut payload)
        .map_err(|_| FixtureError::InvalidFrame)?;
    Ok(Some(payload))
}

/// Writes one bounded four-byte big-endian fixture frame.
///
/// # Errors
///
/// Rejects empty or oversized payloads before writing a prefix.
pub fn write_frame(writer: &mut impl Write, payload: &[u8]) -> Result<(), FixtureError> {
    if payload.is_empty() || payload.len() > MAX_FIXTURE_FRAME_BYTES {
        return Err(FixtureError::InvalidFrame);
    }
    let length = u32::try_from(payload.len()).map_err(|_| FixtureError::InvalidFrame)?;
    writer
        .write_all(&length.to_be_bytes())
        .and_then(|()| writer.write_all(payload))
        .map_err(|_| FixtureError::InvalidFrame)
}

/// Returns a non-secret child-lifetime nonce that changes on a new process start.
#[must_use]
pub fn process_nonce() -> String {
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    format!("fixture-{:x}-{timestamp:x}", std::process::id())
}

fn validate_workspace_root(root: PathBuf) -> Result<PathBuf, FixtureError> {
    let metadata = fs::symlink_metadata(&root).map_err(|_| FixtureError::WorkspaceUnavailable)?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(FixtureError::WorkspaceUnavailable);
    }
    Ok(root)
}

fn resolve_write_target(root: &Path, relative: &str) -> Result<PathBuf, FixtureError> {
    let path = Path::new(relative);
    if relative.is_empty()
        || path.is_absolute()
        || !path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
    {
        return Err(FixtureError::UnsafeWorkspacePath);
    }
    let mut target = root.to_path_buf();
    let components = path.components().collect::<Vec<_>>();
    for component in &components[..components.len().saturating_sub(1)] {
        target.push(component.as_os_str());
        let metadata =
            fs::symlink_metadata(&target).map_err(|_| FixtureError::WorkspaceUnavailable)?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(FixtureError::UnsafeWorkspacePath);
        }
    }
    let file_name = components
        .last()
        .ok_or(FixtureError::UnsafeWorkspacePath)?
        .as_os_str();
    target.push(file_name);
    if fs::symlink_metadata(&target).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        return Err(FixtureError::UnsafeWorkspacePath);
    }
    Ok(target)
}

fn parse_decimal(value: &[u8]) -> Result<u64, FixtureError> {
    let value = std::str::from_utf8(value).map_err(|_| FixtureError::InvalidSilence)?;
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(FixtureError::InvalidSilence);
    }
    value.parse().map_err(|_| FixtureError::InvalidSilence)
}

fn parse_exit_status(value: &[u8]) -> Result<i32, FixtureError> {
    let value = std::str::from_utf8(value).map_err(|_| FixtureError::InvalidExitStatus)?;
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(FixtureError::InvalidExitStatus);
    }
    let status = value.parse().map_err(|_| FixtureError::InvalidExitStatus)?;
    if !(0..=255).contains(&status) {
        return Err(FixtureError::InvalidExitStatus);
    }
    Ok(status)
}

fn split_once_byte(bytes: &[u8], delimiter: u8) -> Option<(&[u8], &[u8])> {
    let index = bytes.iter().position(|byte| *byte == delimiter)?;
    Some((&bytes[..index], &bytes[index + 1..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(root: Option<PathBuf>) -> Fixture {
        Fixture::new(
            "nonce-test".into(),
            "ses-fixture".into(),
            "att-fixture".into(),
            root,
        )
        .expect("valid fixture")
    }

    #[test]
    fn ping_echo_and_identity_preserve_the_same_child_nonce_and_opaque_bytes() {
        let fixture = fixture(None);
        assert_eq!(
            fixture.handle(b"PING"),
            Ok(FixtureAction::Respond(b"PONG\0nonce-test".to_vec()))
        );
        assert_eq!(
            fixture.handle(b"ECHO\0one\0\xff"),
            Ok(FixtureAction::Respond(b"one\0\xff".to_vec()))
        );
        assert_eq!(
            fixture.handle(b"IDENTITY"),
            Ok(FixtureAction::Respond(
                b"IDENTITY\0ses-fixture\0att-fixture".to_vec()
            ))
        );
    }

    #[test]
    fn workspace_write_is_confined_and_returns_the_exact_digest() {
        let root = std::env::temp_dir().join(format!(
            "remuda-fixture-{}-{}",
            std::process::id(),
            process_nonce()
        ));
        fs::create_dir(&root).expect("create workspace root");
        fs::create_dir(root.join("artifacts")).expect("create workspace child");
        let fixture = fixture(Some(root.clone()));
        assert_eq!(
            fixture.handle(b"WRITE\0../escape\0bytes"),
            Err(FixtureError::UnsafeWorkspacePath)
        );
        let response = fixture
            .handle(b"WRITE\0artifacts/result.bin\0bytes\0\xff")
            .expect("write confined artifact");
        assert_eq!(
            response,
            FixtureAction::Respond(
                b"WRITE_OK\0f21f87c5c9de5f9cd9356f3ba26873f6b528b34abef02c24356c8c9621c042f1"
                    .to_vec()
            )
        );
        assert_eq!(
            fs::read(root.join("artifacts/result.bin")).expect("read written artifact"),
            b"bytes\0\xff"
        );
        fs::remove_dir_all(root).expect("remove temporary workspace root");
    }

    #[cfg(unix)]
    #[test]
    fn workspace_write_refuses_unavailable_and_symlinked_paths() {
        use std::os::unix::fs::symlink;

        let unavailable = fixture(None);
        assert_eq!(
            unavailable.handle(b"WRITE\0artifact.bin\0bytes"),
            Err(FixtureError::WorkspaceUnavailable)
        );

        let root = std::env::temp_dir().join(format!(
            "remuda-fixture-{}-{}",
            std::process::id(),
            process_nonce()
        ));
        let outside = std::env::temp_dir().join(format!(
            "remuda-fixture-outside-{}-{}",
            std::process::id(),
            process_nonce()
        ));
        fs::create_dir(&root).expect("create workspace root");
        fs::create_dir(&outside).expect("create outside directory");
        symlink(&outside, root.join("linked")).expect("create unsafe workspace link");
        let fixture = fixture(Some(root.clone()));
        assert_eq!(
            fixture.handle(b"WRITE\0linked/escape.bin\0bytes"),
            Err(FixtureError::UnsafeWorkspacePath)
        );
        assert_eq!(
            fixture.handle(b"WRITE\0linked\0bytes"),
            Err(FixtureError::UnsafeWorkspacePath)
        );
        assert!(
            !outside.join("escape.bin").exists(),
            "fixture must not follow the workspace symlink"
        );
        fs::remove_dir_all(root).expect("remove temporary workspace root");
        fs::remove_dir_all(outside).expect("remove temporary outside directory");
    }

    #[test]
    fn frame_round_trip_and_exit_silence_bounds_are_typed() {
        let fixture = fixture(None);
        let mut framed = Vec::new();
        write_frame(&mut framed, b"EXIT\x007").expect("write frame");
        assert_eq!(
            read_frame(&mut &framed[..]),
            Ok(Some(b"EXIT\x007".to_vec()))
        );
        assert_eq!(
            fixture.handle(b"EXIT\x007"),
            Ok(FixtureAction::RespondThenExit(b"EXIT_OK\x007".to_vec(), 7))
        );
        assert_eq!(
            fixture.handle(b"SILENCE\x0010001"),
            Err(FixtureError::InvalidSilence)
        );
    }
}
