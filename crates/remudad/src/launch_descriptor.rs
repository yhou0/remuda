//! Provider-private launch descriptor framing.
//!
//! This is deliberately not part of `remuda-wire`: guest bootstrap happens before a public
//! Remuda control or attach stream exists.

#![allow(dead_code)] // LD-03 is intentionally not wired into Tart until the LD-05 delivery slice.

use remuda_core::{
    AbsoluteGuestPath, AttachTokenHash, AttemptId, BootstrapSecret, LaunchDescriptor,
    MAX_LAUNCH_DESCRIPTOR_BYTES, RelayDescriptor, SessionId, WorkloadSpec,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;
use std::io::{self, Read, Write};

const MAX_JSON_DEPTH: usize = 16;

/// A non-secret, typed failure while handling the provider-private launch prelude.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LaunchDescriptorError {
    /// The four-byte private frame declared a zero-byte payload.
    EmptyFrame,
    /// The four-byte private frame exceeded the fixed descriptor bound.
    FrameTooLarge,
    /// The private frame ended before its length prefix or payload completed.
    TruncatedFrame,
    /// The payload did not match the closed v1 schema or its domain bounds.
    Malformed,
    /// The JSON nesting budget was exceeded before schema conversion.
    NestingExceeded,
    /// The payload was valid JSON but not the one canonical v1 representation.
    NonCanonical,
    /// The provider could not write the private descriptor transport.
    Transport,
}

impl fmt::Display for LaunchDescriptorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::EmptyFrame => "private launch descriptor frame is empty",
            Self::FrameTooLarge => "private launch descriptor frame exceeds its fixed limit",
            Self::TruncatedFrame => "private launch descriptor frame is truncated",
            Self::Malformed => "private launch descriptor is malformed",
            Self::NestingExceeded => "private launch descriptor nesting exceeds its fixed limit",
            Self::NonCanonical => "private launch descriptor is not canonical",
            Self::Transport => "private launch descriptor transport failed",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for LaunchDescriptorError {}

/// Encodes a descriptor's closed canonical JSON payload, excluding the four-byte prefix.
pub(crate) fn encode_payload(
    descriptor: &LaunchDescriptor,
) -> Result<Vec<u8>, LaunchDescriptorError> {
    let payload = serde_json::to_vec(&DescriptorV1::from(descriptor))
        .map_err(|_| LaunchDescriptorError::Transport)?;
    if payload.is_empty() {
        return Err(LaunchDescriptorError::EmptyFrame);
    }
    if payload.len() > MAX_LAUNCH_DESCRIPTOR_BYTES {
        return Err(LaunchDescriptorError::FrameTooLarge);
    }
    Ok(payload)
}

/// Encodes the exact private stdin prelude used by the fixed guest relay.
pub(crate) fn encode_frame(
    descriptor: &LaunchDescriptor,
) -> Result<Vec<u8>, LaunchDescriptorError> {
    let payload = encode_payload(descriptor)?;
    let length = u32::try_from(payload.len()).map_err(|_| LaunchDescriptorError::FrameTooLarge)?;
    let mut frame = Vec::with_capacity(4 + payload.len());
    frame.extend_from_slice(&length.to_be_bytes());
    frame.extend_from_slice(&payload);
    Ok(frame)
}

/// Writes one descriptor frame without closing the writer; application bytes may follow it.
pub(crate) fn write_frame(
    writer: &mut impl Write,
    descriptor: &LaunchDescriptor,
) -> Result<(), LaunchDescriptorError> {
    writer
        .write_all(&encode_frame(descriptor)?)
        .map_err(|_| LaunchDescriptorError::Transport)
}

/// Reads exactly one descriptor frame without consuming any subsequent application bytes.
pub(crate) fn read_frame(
    reader: &mut impl Read,
) -> Result<LaunchDescriptor, LaunchDescriptorError> {
    let mut prefix = [0_u8; 4];
    read_exact(reader, &mut prefix)?;
    let payload_length = usize::try_from(u32::from_be_bytes(prefix))
        .map_err(|_| LaunchDescriptorError::FrameTooLarge)?;
    if payload_length == 0 {
        return Err(LaunchDescriptorError::EmptyFrame);
    }
    if payload_length > MAX_LAUNCH_DESCRIPTOR_BYTES {
        return Err(LaunchDescriptorError::FrameTooLarge);
    }
    let mut payload = vec![0_u8; payload_length];
    read_exact(reader, &mut payload)?;
    decode_payload(&payload)
}

/// Decodes one complete canonical descriptor payload.
pub(crate) fn decode_payload(payload: &[u8]) -> Result<LaunchDescriptor, LaunchDescriptorError> {
    if payload.is_empty() {
        return Err(LaunchDescriptorError::EmptyFrame);
    }
    if payload.len() > MAX_LAUNCH_DESCRIPTOR_BYTES {
        return Err(LaunchDescriptorError::FrameTooLarge);
    }
    let value: Value =
        serde_json::from_slice(payload).map_err(|_| LaunchDescriptorError::Malformed)?;
    if json_depth(&value) > MAX_JSON_DEPTH {
        return Err(LaunchDescriptorError::NestingExceeded);
    }
    let decoded: DescriptorV1 =
        serde_json::from_value(value).map_err(|_| LaunchDescriptorError::Malformed)?;
    let descriptor = LaunchDescriptor::try_from(decoded)?;
    if encode_payload(&descriptor)? != payload {
        return Err(LaunchDescriptorError::NonCanonical);
    }
    Ok(descriptor)
}

fn read_exact(reader: &mut impl Read, bytes: &mut [u8]) -> Result<(), LaunchDescriptorError> {
    reader
        .read_exact(bytes)
        .map_err(|error| match error.kind() {
            io::ErrorKind::UnexpectedEof => LaunchDescriptorError::TruncatedFrame,
            _ => LaunchDescriptorError::Transport,
        })
}

fn json_depth(value: &Value) -> usize {
    match value {
        Value::Array(items) => 1 + items.iter().map(json_depth).max().unwrap_or(0),
        Value::Object(fields) => 1 + fields.values().map(json_depth).max().unwrap_or(0),
        _ => 1,
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct DescriptorV1 {
    descriptor_version: u16,
    session_id: String,
    attempt_id: String,
    image_digest: String,
    created_at_epoch_ms: u64,
    expires_at_epoch_ms: u64,
    guest_workspace: String,
    relay_identity: String,
    workload: WorkloadV1,
    attach_token_hash: String,
    bootstrap: Option<BootstrapV1>,
    relay: RelayV1,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WorkloadV1 {
    argv: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct BootstrapV1 {
    id: String,
    expires_at_epoch_ms: u64,
    target: String,
    bytes_base64: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RelayV1 {
    protocol_version: u16,
    maximum_frame_bytes: usize,
}

impl From<&LaunchDescriptor> for DescriptorV1 {
    fn from(descriptor: &LaunchDescriptor) -> Self {
        let bootstrap = descriptor.bootstrap().map(|bootstrap| {
            let metadata = bootstrap.metadata();
            BootstrapV1 {
                id: metadata.id,
                expires_at_epoch_ms: metadata.expires_at_epoch_ms,
                target: metadata.guest_path.to_string(),
                bytes_base64: encode_base64(bootstrap.bytes().as_bytes()),
            }
        });
        Self {
            descriptor_version: descriptor.descriptor_version(),
            session_id: descriptor.session_id().to_string(),
            attempt_id: descriptor.attempt_id().to_string(),
            image_digest: descriptor.image_digest().to_owned(),
            created_at_epoch_ms: descriptor.created_at_epoch_ms(),
            expires_at_epoch_ms: descriptor.expires_at_epoch_ms(),
            guest_workspace: descriptor.guest_workspace().to_string(),
            relay_identity: descriptor.relay_identity().to_owned(),
            workload: WorkloadV1 {
                argv: descriptor.workload().argv().to_vec(),
            },
            attach_token_hash: hex_encode(descriptor.attach_token_hash().as_bytes()),
            bootstrap,
            relay: RelayV1 {
                protocol_version: descriptor.relay().protocol_version(),
                maximum_frame_bytes: descriptor.relay().maximum_frame_bytes(),
            },
        }
    }
}

impl TryFrom<DescriptorV1> for LaunchDescriptor {
    type Error = LaunchDescriptorError;

    fn try_from(value: DescriptorV1) -> Result<Self, Self::Error> {
        let bootstrap = value
            .bootstrap
            .map(|bootstrap| {
                BootstrapSecret::new(
                    bootstrap.id,
                    bootstrap.expires_at_epoch_ms,
                    AbsoluteGuestPath::parse(bootstrap.target)
                        .map_err(|_| LaunchDescriptorError::Malformed)?,
                    decode_base64(&bootstrap.bytes_base64)?,
                )
                .map_err(|_| LaunchDescriptorError::Malformed)
            })
            .transpose()?;
        LaunchDescriptor::new(
            value.descriptor_version,
            SessionId::parse(value.session_id).map_err(|_| LaunchDescriptorError::Malformed)?,
            AttemptId::parse(value.attempt_id).map_err(|_| LaunchDescriptorError::Malformed)?,
            value.image_digest,
            value.created_at_epoch_ms,
            value.expires_at_epoch_ms,
            AbsoluteGuestPath::parse(value.guest_workspace)
                .map_err(|_| LaunchDescriptorError::Malformed)?,
            value.relay_identity,
            WorkloadSpec::new(value.workload.argv).map_err(|_| LaunchDescriptorError::Malformed)?,
            decode_attach_token_hash(&value.attach_token_hash)?,
            bootstrap,
            RelayDescriptor::new(
                value.relay.protocol_version,
                value.relay.maximum_frame_bytes,
            )
            .map_err(|_| LaunchDescriptorError::Malformed)?,
        )
        .map_err(|_| LaunchDescriptorError::Malformed)
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(encoded, "{byte:02x}");
    }
    encoded
}

fn decode_attach_token_hash(value: &str) -> Result<AttachTokenHash, LaunchDescriptorError> {
    if value.len() != 64 {
        return Err(LaunchDescriptorError::Malformed);
    }
    let mut bytes = [0_u8; 32];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16)
            .map_err(|_| LaunchDescriptorError::Malformed)?;
    }
    Ok(AttachTokenHash::from_bytes(bytes))
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0];
        let second = *chunk.get(1).unwrap_or(&0);
        let third = *chunk.get(2).unwrap_or(&0);
        encoded.push(char::from(TABLE[usize::from(first >> 2)]));
        encoded.push(char::from(
            TABLE[usize::from(((first & 0x03) << 4) | (second >> 4))],
        ));
        encoded.push(if chunk.len() > 1 {
            char::from(TABLE[usize::from(((second & 0x0f) << 2) | (third >> 6))])
        } else {
            '='
        });
        encoded.push(if chunk.len() > 2 {
            char::from(TABLE[usize::from(third & 0x3f)])
        } else {
            '='
        });
    }
    encoded
}

fn decode_base64(value: &str) -> Result<Vec<u8>, LaunchDescriptorError> {
    if value.is_empty() || value.len() % 4 != 0 {
        return Err(LaunchDescriptorError::Malformed);
    }
    let mut decoded = Vec::with_capacity(value.len() / 4 * 3);
    for (index, quartet) in value.as_bytes().chunks_exact(4).enumerate() {
        let last = index == value.len() / 4 - 1;
        let first = base64_value(quartet[0])?;
        let second = base64_value(quartet[1])?;
        let third = padding_or_value(quartet[2], last)?;
        let fourth = padding_or_value(quartet[3], last)?;
        if third.is_none() && fourth.is_some() {
            return Err(LaunchDescriptorError::Malformed);
        }
        decoded.push((first << 2) | (second >> 4));
        if let Some(third) = third {
            decoded.push((second << 4) | (third >> 2));
            if let Some(fourth) = fourth {
                decoded.push((third << 6) | fourth);
            }
        }
    }
    Ok(decoded)
}

fn padding_or_value(byte: u8, last: bool) -> Result<Option<u8>, LaunchDescriptorError> {
    if byte == b'=' {
        if last {
            Ok(None)
        } else {
            Err(LaunchDescriptorError::Malformed)
        }
    } else {
        base64_value(byte).map(Some)
    }
}

fn base64_value(byte: u8) -> Result<u8, LaunchDescriptorError> {
    match byte {
        b'A'..=b'Z' => Ok(byte - b'A'),
        b'a'..=b'z' => Ok(byte - b'a' + 26),
        b'0'..=b'9' => Ok(byte - b'0' + 52),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err(LaunchDescriptorError::Malformed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use remuda_core::{LAUNCH_DESCRIPTOR_VERSION_V1, RELAY_PROTOCOL_VERSION_V1};
    use std::io::Cursor;

    fn descriptor() -> LaunchDescriptor {
        LaunchDescriptor::new(
            LAUNCH_DESCRIPTOR_VERSION_V1,
            SessionId::parse("ses_codec_test").expect("valid session"),
            AttemptId::parse("att-codec-test").expect("valid attempt"),
            "ghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            10,
            30,
            AbsoluteGuestPath::parse("/Users/admin/remuda").expect("safe workspace"),
            "relay-ses_codec_test".into(),
            WorkloadSpec::new(vec!["/usr/local/bin/remuda-fixture".into(), "--serve".into()])
                .expect("valid workload"),
            AttachTokenHash::from_bytes([4; 32]),
            Some(
                BootstrapSecret::new(
                    "bootstrap-codec-test",
                    20,
                    AbsoluteGuestPath::parse("/private/remuda/bootstrap").expect("safe target"),
                    vec![0, 0xff, b'a', b'=', b'\n'],
                )
                .expect("valid bootstrap"),
            ),
            RelayDescriptor::new(RELAY_PROTOCOL_VERSION_V1, MAX_LAUNCH_DESCRIPTOR_BYTES)
                .expect("valid relay"),
        )
        .expect("valid descriptor")
    }

    #[test]
    fn canonical_payload_round_trips_with_exact_private_bytes() {
        let descriptor = descriptor();
        let payload = encode_payload(&descriptor).expect("encode payload");

        assert_eq!(
            decode_payload(&payload).expect("decode payload"),
            descriptor
        );
        assert!(
            std::str::from_utf8(&payload)
                .expect("payload json")
                .contains("AP9hPQo=")
        );
    }

    #[test]
    fn descriptor_frame_decodes_across_every_chunk_boundary_and_preserves_application_bytes() {
        let frame = encode_frame(&descriptor()).expect("encode frame");
        for chunk_size in 1..=frame.len() {
            let mut reader = ChunkedReader::new(frame.clone(), chunk_size);
            assert_eq!(
                read_frame(&mut reader).expect("decode split frame"),
                descriptor()
            );
        }

        let mut stream = Cursor::new([frame.as_slice(), b"\0application"].concat());
        let _ = read_frame(&mut stream).expect("decode frame prelude");
        let mut application = Vec::new();
        stream
            .read_to_end(&mut application)
            .expect("read remaining bytes");
        assert_eq!(application, b"\0application");
    }

    #[test]
    fn descriptor_rejects_unknown_fields_nesting_noncanonical_and_bad_frames() {
        let payload = encode_payload(&descriptor()).expect("encode payload");
        let mut value: Value = serde_json::from_slice(&payload).expect("payload json");
        value
            .as_object_mut()
            .expect("object")
            .insert("unexpected".into(), Value::Null);
        let unknown = serde_json::to_vec(&value).expect("encode mutation");
        assert_eq!(
            decode_payload(&unknown),
            Err(LaunchDescriptorError::Malformed)
        );
        let mut nested = vec![b'['; MAX_JSON_DEPTH + 1];
        nested.extend_from_slice(b"0");
        nested.extend(std::iter::repeat_n(b']', MAX_JSON_DEPTH + 1));
        assert_eq!(
            decode_payload(&nested),
            Err(LaunchDescriptorError::NestingExceeded)
        );
        let mut trailing = payload.clone();
        trailing.push(b'\n');
        assert_eq!(
            decode_payload(&trailing),
            Err(LaunchDescriptorError::NonCanonical)
        );
        assert_eq!(
            decode_payload(&vec![b'x'; MAX_LAUNCH_DESCRIPTOR_BYTES + 1]),
            Err(LaunchDescriptorError::FrameTooLarge)
        );
        assert_eq!(
            read_frame(&mut Cursor::new(vec![0, 0, 0])),
            Err(LaunchDescriptorError::TruncatedFrame)
        );
        let too_large = u32::try_from(MAX_LAUNCH_DESCRIPTOR_BYTES + 1)
            .expect("descriptor bound fits in the frame prefix");
        assert_eq!(
            read_frame(&mut Cursor::new(too_large.to_be_bytes())),
            Err(LaunchDescriptorError::FrameTooLarge)
        );
    }

    #[test]
    fn descriptor_rejects_bad_base64_and_oversized_combined_payload() {
        let payload = encode_payload(&descriptor()).expect("encode payload");
        let mut value: Value = serde_json::from_slice(&payload).expect("payload json");
        value["bootstrap"]["bytes_base64"] = Value::String("====".into());
        assert_eq!(
            decode_payload(&serde_json::to_vec(&value).expect("encode mutation")),
            Err(LaunchDescriptorError::Malformed)
        );

        let oversized = LaunchDescriptor::new(
            LAUNCH_DESCRIPTOR_VERSION_V1,
            SessionId::parse("ses_codec_oversized").expect("valid session"),
            AttemptId::parse("att-codec-oversized").expect("valid attempt"),
            "ghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            10,
            30,
            AbsoluteGuestPath::parse("/Users/admin/remuda").expect("safe workspace"),
            "relay-ses_codec_oversized".into(),
            WorkloadSpec::new(vec!["x".repeat(4095); 8]).expect("maximum workload"),
            AttachTokenHash::from_bytes([5; 32]),
            Some(
                BootstrapSecret::new(
                    "bootstrap-oversized",
                    20,
                    AbsoluteGuestPath::parse("/private/remuda/bootstrap").expect("safe target"),
                    vec![1; 32 * 1024],
                )
                .expect("maximum bootstrap"),
            ),
            RelayDescriptor::v1(),
        )
        .expect("valid domain descriptor");
        assert_eq!(
            encode_payload(&oversized),
            Err(LaunchDescriptorError::FrameTooLarge)
        );
    }

    struct ChunkedReader {
        bytes: Vec<u8>,
        offset: usize,
        chunk_size: usize,
    }

    impl ChunkedReader {
        fn new(bytes: Vec<u8>, chunk_size: usize) -> Self {
            Self {
                bytes,
                offset: 0,
                chunk_size,
            }
        }
    }

    impl Read for ChunkedReader {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let remaining = &self.bytes[self.offset..];
            let count = remaining.len().min(self.chunk_size).min(buffer.len());
            buffer[..count].copy_from_slice(&remaining[..count]);
            self.offset += count;
            Ok(count)
        }
    }
}
