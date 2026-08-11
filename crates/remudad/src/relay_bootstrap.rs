//! Provider-side delivery and acknowledgement for the fixed guest relay bootstrap prelude.

#![allow(dead_code)] // LD-05 prepares this seam before GR-02 makes it Tart-lifecycle reachable.

use crate::launch_descriptor::{LaunchDescriptorError, write_frame};
use remuda_core::{AttemptId, LaunchDescriptor, SessionId};
use std::fmt;
use std::io::{Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;

const MAX_RELAY_ACK_BYTES: usize = 512;

/// A non-secret failure while delivering one descriptor to the fixed guest relay.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RelayBootstrapError {
    /// The bounded private descriptor could not be encoded or sent.
    Descriptor,
    /// The relay closed before its acknowledgement completed.
    AckClosed,
    /// The relay acknowledgement exceeded its fixed bound.
    AckTooLarge,
    /// The relay acknowledgement was not valid UTF-8.
    AckNotUtf8,
    /// The relay acknowledgement did not exactly identify the descriptor attempt.
    AckMismatch,
    /// The private bootstrap transport failed.
    Transport,
}

impl fmt::Display for RelayBootstrapError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Descriptor => "private launch descriptor delivery failed",
            Self::AckClosed => "guest relay closed before bootstrap acknowledgement",
            Self::AckTooLarge => "guest relay bootstrap acknowledgement exceeds its fixed limit",
            Self::AckNotUtf8 => "guest relay bootstrap acknowledgement is not UTF-8",
            Self::AckMismatch => "guest relay bootstrap acknowledgement did not match the attempt",
            Self::Transport => "guest relay bootstrap transport failed",
        })
    }
}

impl std::error::Error for RelayBootstrapError {}

impl From<LaunchDescriptorError> for RelayBootstrapError {
    fn from(_: LaunchDescriptorError) -> Self {
        Self::Descriptor
    }
}

/// Delivers exactly one private descriptor, closes its input direction, and verifies the relay's
/// exact acknowledgement before the caller can expose any application bytes.
pub(crate) fn deliver_descriptor(
    stream: &mut UnixStream,
    descriptor: &LaunchDescriptor,
) -> Result<(), RelayBootstrapError> {
    write_frame(stream, descriptor)?;
    stream
        .shutdown(Shutdown::Write)
        .map_err(|_| RelayBootstrapError::Transport)?;
    read_ready_ack(stream, descriptor.session_id(), descriptor.attempt_id())
}

/// Delivers one descriptor over split process pipes, closes the writer by ownership, and verifies
/// the exact acknowledgement from the paired reader.
pub(crate) fn deliver_descriptor_to<W: Write, R: Read>(
    mut writer: W,
    reader: &mut R,
    descriptor: &LaunchDescriptor,
) -> Result<(), RelayBootstrapError> {
    write_frame(&mut writer, descriptor)?;
    writer.flush().map_err(|_| RelayBootstrapError::Transport)?;
    drop(writer);
    read_ready_ack(reader, descriptor.session_id(), descriptor.attempt_id())
}

fn read_ready_ack(
    stream: &mut impl Read,
    session_id: &SessionId,
    attempt_id: &AttemptId,
) -> Result<(), RelayBootstrapError> {
    let mut bytes = Vec::with_capacity(64);
    let mut next = [0_u8; 1];
    loop {
        let count = stream
            .read(&mut next)
            .map_err(|_| RelayBootstrapError::Transport)?;
        if count == 0 {
            return Err(RelayBootstrapError::AckClosed);
        }
        bytes.push(next[0]);
        if bytes.len() > MAX_RELAY_ACK_BYTES {
            return Err(RelayBootstrapError::AckTooLarge);
        }
        if next[0] == b'\n' {
            let ack = std::str::from_utf8(&bytes).map_err(|_| RelayBootstrapError::AckNotUtf8)?;
            let expected = format!(
                "REMUDA_RELAY_READY v1 {} {}\n",
                session_id.as_str(),
                attempt_id.as_str()
            );
            return if ack == expected {
                Ok(())
            } else {
                Err(RelayBootstrapError::AckMismatch)
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch_descriptor::read_frame;
    use remuda_core::{
        AbsoluteGuestPath, BootstrapSecret, LAUNCH_DESCRIPTOR_VERSION_V1, LaunchDescriptor,
        RelayDescriptor, WorkloadSpec,
    };
    use std::io::Write;
    use std::sync::mpsc;
    use std::thread;

    fn descriptor() -> LaunchDescriptor {
        LaunchDescriptor::new(
            LAUNCH_DESCRIPTOR_VERSION_V1,
            SessionId::parse("ses_relay_bootstrap").expect("valid session"),
            AttemptId::parse("att-relay-bootstrap").expect("valid attempt"),
            "ghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            10,
            30,
            AbsoluteGuestPath::parse("/Users/admin/remuda").expect("safe workspace"),
            "relay-ses_relay_bootstrap".into(),
            WorkloadSpec::new(vec!["/usr/local/bin/remuda-fixture".into(), "--serve".into()])
                .expect("valid workload"),
            remuda_core::AttachTokenHash::from_bytes([2; 32]),
            Some(
                BootstrapSecret::new(
                    "bootstrap-relay",
                    20,
                    AbsoluteGuestPath::parse("/private/remuda/bootstrap").expect("safe target"),
                    b"relay-bootstrap-marker".to_vec(),
                )
                .expect("valid bootstrap"),
            ),
            RelayDescriptor::v1(),
        )
        .expect("valid descriptor")
    }

    #[test]
    fn relay_receives_exact_descriptor_before_ack_and_output() {
        let descriptor = descriptor();
        let (mut provider, mut relay) = UnixStream::pair().expect("socket pair");
        let expected = descriptor.clone();
        let (received_sender, received_receiver) = mpsc::sync_channel(1);
        let relay_thread = thread::spawn(move || {
            let received = read_frame(&mut relay).expect("read descriptor frame");
            received_sender.send(received).expect("record descriptor");
            relay
                .write_all(b"REMUDA_RELAY_READY v1 ses_relay_bootstrap att-relay-bootstrap\n\0app")
                .expect("write acknowledgement and application bytes");
        });

        deliver_descriptor(&mut provider, &descriptor).expect("exact acknowledgement");
        assert_eq!(
            received_receiver.recv().expect("received descriptor"),
            expected
        );
        let mut application = Vec::new();
        provider
            .read_to_end(&mut application)
            .expect("read application bytes after acknowledgement");
        assert_eq!(application, b"\0app");
        relay_thread.join().expect("relay thread");
    }

    #[test]
    fn relay_rejects_wrong_missing_oversized_and_non_utf8_acknowledgements() {
        let cases = [
            (
                b"REMUDA_RELAY_READY v1 ses_other att-relay-bootstrap\n".as_slice(),
                RelayBootstrapError::AckMismatch,
            ),
            (b"\xff\n".as_slice(), RelayBootstrapError::AckNotUtf8),
        ];
        for (ack, expected) in cases {
            let (mut provider, mut relay) = UnixStream::pair().expect("socket pair");
            let payload = ack.to_vec();
            let relay_thread = thread::spawn(move || {
                let _ = read_frame(&mut relay).expect("read descriptor frame");
                relay
                    .write_all(&payload)
                    .expect("write invalid acknowledgement");
            });
            assert_eq!(
                deliver_descriptor(&mut provider, &descriptor()),
                Err(expected)
            );
            relay_thread.join().expect("relay thread");
        }

        let (mut provider, mut relay) = UnixStream::pair().expect("socket pair");
        let relay_thread = thread::spawn(move || {
            let _ = read_frame(&mut relay).expect("read descriptor frame");
            relay
                .write_all(&vec![b'x'; 513])
                .expect("write oversized acknowledgement");
        });
        assert_eq!(
            deliver_descriptor(&mut provider, &descriptor()),
            Err(RelayBootstrapError::AckTooLarge)
        );
        relay_thread.join().expect("relay thread");

        let (mut provider, mut relay) = UnixStream::pair().expect("socket pair");
        let relay_thread = thread::spawn(move || {
            let _ = read_frame(&mut relay).expect("read descriptor frame");
            drop(relay);
        });
        assert_eq!(
            deliver_descriptor(&mut provider, &descriptor()),
            Err(RelayBootstrapError::AckClosed)
        );
        relay_thread.join().expect("relay thread");
    }
}
