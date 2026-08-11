//! Private relay-attach framing and verifier checks.
//!
//! This is not part of the public Remuda wire protocol. It is carried only after the host has
//! opened the fixed guest relay attach entrypoint.

#[cfg(test)]
use remuda_core::LaunchDescriptor;
use remuda_core::{AttachToken, AttemptId, SessionId};
use serde::{Deserialize, Serialize};
use std::fmt;
#[cfg(test)]
use std::io;
use std::io::{Read, Write};

/// Maximum private relay-attach payload bytes, excluding the length prefix.
pub(crate) const MAX_RELAY_ATTACH_BYTES: usize = 4096;

/// A redacted failure from private relay attachment admission.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RelayAttachError {
    /// The declared frame shape or length is invalid.
    Malformed,
    /// The attach stream ended before the complete frame arrived.
    Truncated,
    /// The frame exceeds the private fixed bound.
    FrameTooLarge,
    /// The frame identity does not match the bootstrapped relay descriptor.
    IdentityMismatch,
    /// The raw private bearer does not match the bootstrapped verifier.
    #[cfg(test)]
    Unauthorized,
    /// A private transport operation failed.
    Transport,
}

impl fmt::Display for RelayAttachError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Malformed => "private relay attach frame is malformed",
            Self::Truncated => "private relay attach frame is truncated",
            Self::FrameTooLarge => "private relay attach frame exceeds its fixed limit",
            Self::IdentityMismatch => "private relay attach identity did not match",
            #[cfg(test)]
            Self::Unauthorized => "private relay attach credential was not authorized",
            Self::Transport => "private relay attach transport failed",
        })
    }
}

impl std::error::Error for RelayAttachError {}

/// Private session-scoped relay attachment proof.
#[derive(Clone, Eq, PartialEq)]
pub(crate) struct RelayAttachRequest {
    session_id: SessionId,
    attempt_id: AttemptId,
    token: AttachToken,
}

impl RelayAttachRequest {
    /// Builds an exact private attach proof after public daemon authentication.
    #[must_use]
    pub(crate) fn new(session_id: SessionId, attempt_id: AttemptId, token: AttachToken) -> Self {
        Self {
            session_id,
            attempt_id,
            token,
        }
    }

    /// Returns the immutable requested session ID.
    #[must_use]
    pub(crate) fn session_id(&self) -> &SessionId {
        &self.session_id
    }

    /// Returns the immutable requested attempt ID.
    #[must_use]
    pub(crate) fn attempt_id(&self) -> &AttemptId {
        &self.attempt_id
    }
}

impl fmt::Debug for RelayAttachRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("RelayAttachRequest([REDACTED])")
    }
}

/// Writes one canonical, length-prefixed private relay attach request.
pub(crate) fn write_frame(
    writer: &mut impl Write,
    request: &RelayAttachRequest,
) -> Result<(), RelayAttachError> {
    let payload =
        serde_json::to_vec(&AttachV1::from(request)).map_err(|_| RelayAttachError::Transport)?;
    if payload.is_empty() {
        return Err(RelayAttachError::Malformed);
    }
    if payload.len() > MAX_RELAY_ATTACH_BYTES {
        return Err(RelayAttachError::FrameTooLarge);
    }
    let length = u32::try_from(payload.len()).map_err(|_| RelayAttachError::FrameTooLarge)?;
    writer
        .write_all(&length.to_be_bytes())
        .and_then(|()| writer.write_all(&payload))
        .map_err(|_| RelayAttachError::Transport)
}

/// Reads one exact private relay attach frame without consuming application bytes after it.
#[cfg(test)]
pub(crate) fn read_frame(reader: &mut impl Read) -> Result<RelayAttachRequest, RelayAttachError> {
    let mut prefix = [0_u8; 4];
    read_exact(reader, &mut prefix)?;
    let length =
        usize::try_from(u32::from_be_bytes(prefix)).map_err(|_| RelayAttachError::FrameTooLarge)?;
    if length == 0 {
        return Err(RelayAttachError::Malformed);
    }
    if length > MAX_RELAY_ATTACH_BYTES {
        return Err(RelayAttachError::FrameTooLarge);
    }
    let mut payload = vec![0_u8; length];
    read_exact(reader, &mut payload)?;
    let decoded: AttachV1 =
        serde_json::from_slice(&payload).map_err(|_| RelayAttachError::Malformed)?;
    let request = RelayAttachRequest::try_from(decoded)?;
    let canonical =
        serde_json::to_vec(&AttachV1::from(&request)).map_err(|_| RelayAttachError::Transport)?;
    if canonical != payload {
        return Err(RelayAttachError::Malformed);
    }
    Ok(request)
}

/// Verifies private attach identity and raw bearer against the accepted descriptor.
#[cfg(test)]
pub(crate) fn verify(
    descriptor: &LaunchDescriptor,
    request: &RelayAttachRequest,
) -> Result<(), RelayAttachError> {
    if descriptor.session_id() != request.session_id()
        || descriptor.attempt_id() != request.attempt_id()
    {
        return Err(RelayAttachError::IdentityMismatch);
    }
    if !descriptor.attach_token_hash().matches(&request.token) {
        return Err(RelayAttachError::Unauthorized);
    }
    Ok(())
}

/// Writes one private attach frame and verifies the relay's exact acknowledgement before the
/// caller forwards application bytes on the same streams.
pub(crate) fn deliver_and_read_ack(
    writer: &mut impl Write,
    reader: &mut impl Read,
    request: &RelayAttachRequest,
) -> Result<(), RelayAttachError> {
    write_frame(writer, request)?;
    writer.flush().map_err(|_| RelayAttachError::Transport)?;
    let mut bytes = Vec::with_capacity(64);
    let mut next = [0_u8; 1];
    loop {
        let count = reader
            .read(&mut next)
            .map_err(|_| RelayAttachError::Transport)?;
        if count == 0 {
            return Err(RelayAttachError::Truncated);
        }
        bytes.push(next[0]);
        if bytes.len() > 512 {
            return Err(RelayAttachError::FrameTooLarge);
        }
        if next[0] == b'\n' {
            let acknowledgement =
                std::str::from_utf8(&bytes).map_err(|_| RelayAttachError::Malformed)?;
            let expected = format!(
                "REMUDA_RELAY_ATTACHED v1 {} {}\n",
                request.session_id().as_str(),
                request.attempt_id().as_str()
            );
            return if acknowledgement == expected {
                Ok(())
            } else {
                Err(RelayAttachError::IdentityMismatch)
            };
        }
    }
}

#[cfg(test)]
fn read_exact(reader: &mut impl Read, bytes: &mut [u8]) -> Result<(), RelayAttachError> {
    reader
        .read_exact(bytes)
        .map_err(|error| match error.kind() {
            io::ErrorKind::UnexpectedEof => RelayAttachError::Truncated,
            _ => RelayAttachError::Transport,
        })
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AttachV1 {
    session_id: String,
    attempt_id: String,
    attach_token: String,
}

impl From<&RelayAttachRequest> for AttachV1 {
    fn from(request: &RelayAttachRequest) -> Self {
        Self {
            session_id: request.session_id.to_string(),
            attempt_id: request.attempt_id.to_string(),
            attach_token: request.token.as_str().to_owned(),
        }
    }
}

#[cfg(test)]
impl TryFrom<AttachV1> for RelayAttachRequest {
    type Error = RelayAttachError;

    fn try_from(value: AttachV1) -> Result<Self, Self::Error> {
        Ok(Self::new(
            SessionId::parse(value.session_id).map_err(|_| RelayAttachError::Malformed)?,
            AttemptId::parse(value.attempt_id).map_err(|_| RelayAttachError::Malformed)?,
            AttachToken::parse(value.attach_token).map_err(|_| RelayAttachError::Malformed)?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use remuda_core::{AbsoluteGuestPath, BootstrapSecret, RelayDescriptor, WorkloadSpec};
    use std::io::Cursor;

    fn descriptor(token: &AttachToken) -> LaunchDescriptor {
        LaunchDescriptor::new(
            remuda_core::LAUNCH_DESCRIPTOR_VERSION_V1,
            SessionId::parse("ses_relay_attach").expect("valid session"),
            AttemptId::parse("att-relay-attach").expect("valid attempt"),
            "ghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            10,
            30,
            AbsoluteGuestPath::parse("/Users/admin/remuda").expect("safe workspace"),
            "relay-ses_relay_attach".into(),
            WorkloadSpec::new(vec!["/usr/local/bin/remuda-fixture".into()]).expect("workload"),
            token.verifier(),
            Some(
                BootstrapSecret::new(
                    "bootstrap-relay-attach",
                    20,
                    AbsoluteGuestPath::parse("/private/remuda/bootstrap").expect("safe target"),
                    b"attach-bootstrap-marker".to_vec(),
                )
                .expect("bootstrap"),
            ),
            RelayDescriptor::v1(),
        )
        .expect("descriptor")
    }

    #[test]
    fn canonical_private_attach_frame_verifies_exact_identity_and_preserves_application_bytes() {
        let token = AttachToken::from_random_bytes([21; 32]);
        let descriptor = descriptor(&token);
        let request = RelayAttachRequest::new(
            descriptor.session_id().clone(),
            descriptor.attempt_id().clone(),
            token,
        );
        let mut bytes = Vec::new();
        write_frame(&mut bytes, &request).expect("write frame");
        bytes.extend_from_slice(b"\0application");
        let mut reader = Cursor::new(bytes);

        let decoded = read_frame(&mut reader).expect("read frame");
        verify(&descriptor, &decoded).expect("verify private proof");
        let mut application = Vec::new();
        reader
            .read_to_end(&mut application)
            .expect("read application bytes");
        assert_eq!(application, b"\0application");
        assert_eq!(format!("{decoded:?}"), "RelayAttachRequest([REDACTED])");
    }

    #[test]
    fn private_attach_rejects_wrong_identity_wrong_bearer_and_malformed_frames() {
        let token = AttachToken::from_random_bytes([22; 32]);
        let descriptor = descriptor(&token);
        let wrong_identity = RelayAttachRequest::new(
            SessionId::parse("ses_other_relay_attach").expect("valid session"),
            descriptor.attempt_id().clone(),
            token.clone(),
        );
        assert_eq!(
            verify(&descriptor, &wrong_identity),
            Err(RelayAttachError::IdentityMismatch)
        );
        let wrong_token = RelayAttachRequest::new(
            descriptor.session_id().clone(),
            descriptor.attempt_id().clone(),
            AttachToken::from_random_bytes([23; 32]),
        );
        assert_eq!(
            verify(&descriptor, &wrong_token),
            Err(RelayAttachError::Unauthorized)
        );
        let mut malformed = Cursor::new(vec![0, 0, 0, 1, b'{']);
        assert_eq!(read_frame(&mut malformed), Err(RelayAttachError::Malformed));
        let mut oversized = Cursor::new(
            (u32::try_from(MAX_RELAY_ATTACH_BYTES + 1).expect("length"))
                .to_be_bytes()
                .to_vec(),
        );
        assert_eq!(
            read_frame(&mut oversized),
            Err(RelayAttachError::FrameTooLarge)
        );
    }

    #[test]
    fn attach_delivery_requires_exact_acknowledgement_without_exposing_the_bearer() {
        let token = AttachToken::from_random_bytes([24; 32]);
        let request = RelayAttachRequest::new(
            SessionId::parse("ses_relay_attach").expect("valid session"),
            AttemptId::parse("att-relay-attach").expect("valid attempt"),
            token,
        );
        let mut delivered = Vec::new();
        let mut acknowledgement =
            Cursor::new(b"REMUDA_RELAY_ATTACHED v1 ses_relay_attach att-relay-attach\n".to_vec());

        deliver_and_read_ack(&mut delivered, &mut acknowledgement, &request)
            .expect("exact private acknowledgement");
        let decoded = read_frame(&mut Cursor::new(delivered)).expect("read delivered request");
        assert_eq!(decoded.session_id(), request.session_id());
        assert_eq!(decoded.attempt_id(), request.attempt_id());

        let mut wrong_acknowledgement =
            Cursor::new(b"REMUDA_RELAY_ATTACHED v1 ses_other att-relay-attach\n".to_vec());
        assert_eq!(
            deliver_and_read_ack(&mut Vec::new(), &mut wrong_acknowledgement, &request),
            Err(RelayAttachError::IdentityMismatch)
        );
    }
}
