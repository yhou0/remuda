//! Deterministic local fixture for the guest relay's one-workload ownership rules.
//!
//! The fixture is not a production host fallback. It lets the daemon crate prove the local
//! Unix-socket and child-count invariants before the same protocol is baked into the Tart image.

#![allow(dead_code)] // GR-02 fixture is composed by Tart only after GR-03/GR-04 are ready.

use remuda_core::{
    AttachToken, AttemptId, GuestRelayPhase, LaunchDescriptor, RelayInspection, SessionId,
};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// The outcome of a bootstrap request for one immutable session identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LocalRelayBootstrapResult {
    /// The fixture created its only child and socket for the identity.
    Started { child_pid: u32 },
    /// The exact descriptor already owns the existing child and socket.
    Existing { child_pid: u32 },
}

/// A fail-closed local relay-fixture failure without descriptor or bootstrap contents.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LocalRelayError {
    /// A different immutable descriptor attempted to reuse a session identity.
    Conflict,
    /// No relay owns the requested session identity.
    NotFound,
    /// Another caller already owns the fixture's one sequential attachment.
    AttachBusy,
    /// The private bearer does not match the bootstrapped descriptor verifier.
    Unauthorized,
    /// The bootstrapped workload already exited and cannot be attached or relaunched in-place.
    ChildExited,
    /// A private root or per-session path already existed or was unsafe.
    UnsafePrivatePath,
    /// The socket or declared workload child could not be created.
    Infrastructure,
}

impl fmt::Display for LocalRelayError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Conflict => "guest relay bootstrap conflicts with the existing session identity",
            Self::NotFound => "guest relay session identity does not exist",
            Self::AttachBusy => "guest relay already has an attached caller",
            Self::Unauthorized => "guest relay attach bearer is not authorized",
            Self::ChildExited => "guest relay workload already exited",
            Self::UnsafePrivatePath => "guest relay private path is unsafe",
            Self::Infrastructure => "guest relay fixture infrastructure failed",
        })
    }
}

impl std::error::Error for LocalRelayError {}

/// Local owner of the fixture's private root and relay records.
pub(crate) struct LocalRelayFixture {
    root: PathBuf,
    entries: BTreeMap<SessionId, LocalRelayEntry>,
    #[cfg(test)]
    fail_private_removal_once: bool,
}

struct LocalRelayEntry {
    descriptor: LaunchDescriptor,
    phase: GuestRelayPhase,
    child: Child,
    listener: UnixListener,
    directory: PathBuf,
    child_stdin: Arc<Mutex<ChildStdin>>,
    attachment: Arc<Mutex<Option<UnixStream>>>,
    attachment_active: Option<Arc<AtomicBool>>,
}

/// One fixture attachment stream bound to an existing workload child.
pub(crate) struct LocalRelayAttachment {
    /// Existing child process identity; attaching never creates it.
    pub(crate) child_pid: u32,
    /// Opaque byte stream after the fixture's exact identity admission.
    pub(crate) stream: UnixStream,
}

impl LocalRelayFixture {
    /// Creates a new owner-private fixture root. The target must not already exist.
    pub(crate) fn new(root: PathBuf) -> Result<Self, LocalRelayError> {
        match fs::symlink_metadata(&root) {
            Ok(_) => return Err(LocalRelayError::UnsafePrivatePath),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(LocalRelayError::Infrastructure),
        }
        fs::create_dir_all(&root).map_err(|_| LocalRelayError::Infrastructure)?;
        set_mode(&root, 0o700)?;
        Ok(Self {
            root,
            entries: BTreeMap::new(),
            #[cfg(test)]
            fail_private_removal_once: false,
        })
    }

    /// Starts exactly one declared child for a new identity, or returns its existing child.
    pub(crate) fn bootstrap(
        &mut self,
        descriptor: LaunchDescriptor,
    ) -> Result<LocalRelayBootstrapResult, LocalRelayError> {
        let session_id = descriptor.session_id().clone();
        if let Some(entry) = self.entries.get_mut(&session_id) {
            return if entry.descriptor == descriptor {
                refresh_child_phase(entry)?;
                if entry.phase == GuestRelayPhase::Failed {
                    return Err(LocalRelayError::ChildExited);
                }
                Ok(LocalRelayBootstrapResult::Existing {
                    child_pid: entry.child.id(),
                })
            } else {
                Err(LocalRelayError::Conflict)
            };
        }

        let directory = self.root.join(session_id.as_str());
        create_private_directory(&directory)?;
        let socket_path = directory.join("relay.sock");
        let Ok(listener) = UnixListener::bind(&socket_path) else {
            let _ = fs::remove_dir_all(&directory);
            return Err(LocalRelayError::Infrastructure);
        };
        if let Err(error) = set_mode(&socket_path, 0o600) {
            drop(listener);
            let _ = fs::remove_dir_all(&directory);
            return Err(error);
        }
        let workload = descriptor.workload().argv();
        let Ok(mut child) = Command::new(&workload[0])
            .args(&workload[1..])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            drop(listener);
            let _ = fs::remove_dir_all(&directory);
            return Err(LocalRelayError::Infrastructure);
        };
        let Some(child_stdin) = child.stdin.take() else {
            let _ = child.kill();
            let _ = child.wait();
            drop(listener);
            let _ = fs::remove_dir_all(&directory);
            return Err(LocalRelayError::Infrastructure);
        };
        let Some(child_stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            drop(listener);
            let _ = fs::remove_dir_all(&directory);
            return Err(LocalRelayError::Infrastructure);
        };
        if child
            .try_wait()
            .map_err(|_| LocalRelayError::Infrastructure)?
            .is_some()
        {
            drop(listener);
            let _ = fs::remove_dir_all(&directory);
            return Err(LocalRelayError::ChildExited);
        }
        let child_pid = child.id();
        let attachment = Arc::new(Mutex::new(None));
        spawn_output_bridge(child_stdout, Arc::clone(&attachment));
        self.entries.insert(
            session_id,
            LocalRelayEntry {
                descriptor,
                phase: GuestRelayPhase::Ready,
                child,
                listener,
                directory,
                child_stdin: Arc::new(Mutex::new(child_stdin)),
                attachment,
                attachment_active: None,
            },
        );
        Ok(LocalRelayBootstrapResult::Started { child_pid })
    }

    /// Returns state without creating a child, socket, or other side effect.
    #[must_use]
    pub(crate) fn inspect(&mut self, session_id: &SessionId) -> Option<GuestRelayPhase> {
        self.inspect_evidence(session_id)
            .ok()
            .map(|evidence| evidence.phase)
    }

    /// Returns exact non-secret relay inspection evidence without starting another child.
    pub(crate) fn inspect_evidence(
        &mut self,
        session_id: &SessionId,
    ) -> Result<RelayInspection, LocalRelayError> {
        let entry = self
            .entries
            .get_mut(session_id)
            .ok_or(LocalRelayError::NotFound)?;
        refresh_child_phase(entry)?;
        Ok(RelayInspection {
            session_id: entry.descriptor.session_id().clone(),
            attempt_id: entry.descriptor.attempt_id().clone(),
            relay_identity: entry.descriptor.relay_identity().to_owned(),
            phase: entry.phase,
        })
    }

    /// Begins the fixture's one sequential attachment without creating another workload child.
    pub(crate) fn attach(
        &mut self,
        session_id: &SessionId,
        attempt_id: &AttemptId,
        attach_token: &AttachToken,
    ) -> Result<LocalRelayAttachment, LocalRelayError> {
        let entry = self
            .entries
            .get_mut(session_id)
            .ok_or(LocalRelayError::NotFound)?;
        if entry.descriptor.attempt_id() != attempt_id {
            return Err(LocalRelayError::Conflict);
        }
        if !entry.descriptor.attach_token_hash().matches(attach_token) {
            return Err(LocalRelayError::Unauthorized);
        }
        refresh_child_phase(entry)?;
        if entry.phase == GuestRelayPhase::Failed {
            return Err(LocalRelayError::ChildExited);
        }
        if entry.phase == GuestRelayPhase::Attached {
            return Err(LocalRelayError::AttachBusy);
        }
        if entry.phase != GuestRelayPhase::Ready {
            return Err(LocalRelayError::Infrastructure);
        }
        let (client, relay) = UnixStream::pair().map_err(|_| LocalRelayError::Infrastructure)?;
        let output = relay
            .try_clone()
            .map_err(|_| LocalRelayError::Infrastructure)?;
        let active = Arc::new(AtomicBool::new(true));
        *entry
            .attachment
            .lock()
            .map_err(|_| LocalRelayError::Infrastructure)? = Some(output);
        entry.attachment_active = Some(Arc::clone(&active));
        spawn_input_bridge(relay, Arc::clone(&entry.child_stdin), active);
        entry.phase = GuestRelayPhase::Attached;
        Ok(LocalRelayAttachment {
            child_pid: entry.child.id(),
            stream: client,
        })
    }

    /// Records a caller disconnect while retaining the same child for a later attachment.
    pub(crate) fn detach(&mut self, session_id: &SessionId) -> Result<(), LocalRelayError> {
        let entry = self
            .entries
            .get_mut(session_id)
            .ok_or(LocalRelayError::NotFound)?;
        if entry.phase != GuestRelayPhase::Attached {
            return Err(LocalRelayError::Infrastructure);
        }
        if let Some(active) = entry.attachment_active.take() {
            active.store(false, Ordering::Release);
        }
        *entry
            .attachment
            .lock()
            .map_err(|_| LocalRelayError::Infrastructure)? = None;
        entry.phase = GuestRelayPhase::Ready;
        Ok(())
    }

    /// Removes the known child and all private fixture state for one identity.
    pub(crate) fn stop(&mut self, session_id: &SessionId) -> Result<(), LocalRelayError> {
        #[cfg(test)]
        let inject_private_removal_failure = std::mem::take(&mut self.fail_private_removal_once);
        let Some(entry) = self.entries.get_mut(session_id) else {
            return Ok(());
        };
        entry.phase = GuestRelayPhase::Stopping;
        if let Some(active) = entry.attachment_active.take() {
            active.store(false, Ordering::Release);
        }
        *entry
            .attachment
            .lock()
            .map_err(|_| LocalRelayError::Infrastructure)? = None;
        match entry.child.try_wait() {
            Ok(Some(_)) => {}
            Ok(None) => {
                entry
                    .child
                    .kill()
                    .map_err(|_| LocalRelayError::Infrastructure)?;
                entry
                    .child
                    .wait()
                    .map_err(|_| LocalRelayError::Infrastructure)?;
            }
            Err(_) => return Err(LocalRelayError::Infrastructure),
        }
        #[cfg(test)]
        if inject_private_removal_failure {
            return Err(LocalRelayError::Infrastructure);
        }
        fs::remove_dir_all(&entry.directory).map_err(|_| LocalRelayError::Infrastructure)?;
        let entry = self
            .entries
            .remove(session_id)
            .expect("entry remains durable until private absence evidence exists");
        drop(entry.listener);
        Ok(())
    }

    #[cfg(test)]
    fn fail_next_private_removal(&mut self) {
        self.fail_private_removal_once = true;
    }
}

fn refresh_child_phase(entry: &mut LocalRelayEntry) -> Result<(), LocalRelayError> {
    match entry.child.try_wait() {
        Ok(Some(_)) if entry.phase != GuestRelayPhase::Stopping => {
            entry.phase = GuestRelayPhase::Failed;
        }
        Ok(Some(_) | None) => {}
        Err(_) => return Err(LocalRelayError::Infrastructure),
    }
    Ok(())
}

fn spawn_input_bridge(
    mut relay: UnixStream,
    child_stdin: Arc<Mutex<ChildStdin>>,
    active: Arc<AtomicBool>,
) {
    thread::spawn(move || {
        let _ = relay.set_read_timeout(Some(Duration::from_millis(20)));
        let mut bytes = [0_u8; 4096];
        while active.load(Ordering::Acquire) {
            match relay.read(&mut bytes) {
                Ok(count) => {
                    if count == 0 || !active.load(Ordering::Acquire) {
                        return;
                    }
                    let Ok(mut stdin) = child_stdin.lock() else {
                        return;
                    };
                    if stdin.write_all(&bytes[..count]).is_err() {
                        return;
                    }
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                    ) => {}
                Err(_) => return,
            }
        }
    });
}

fn spawn_output_bridge(
    mut child_stdout: impl Read + Send + 'static,
    attachment: Arc<Mutex<Option<UnixStream>>>,
) {
    thread::spawn(move || {
        let mut bytes = [0_u8; 4096];
        loop {
            let Ok(count) = child_stdout.read(&mut bytes) else {
                return;
            };
            if count == 0 {
                return;
            }
            let Ok(mut current) = attachment.lock() else {
                return;
            };
            if let Some(stream) = current.as_mut() {
                if stream.write_all(&bytes[..count]).is_err() {
                    *current = None;
                }
            }
        }
    });
}

impl Drop for LocalRelayFixture {
    fn drop(&mut self) {
        let sessions = self.entries.keys().cloned().collect::<Vec<_>>();
        for session_id in sessions {
            let _ = self.stop(&session_id);
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn create_private_directory(path: &Path) -> Result<(), LocalRelayError> {
    match fs::symlink_metadata(path) {
        Ok(_) => return Err(LocalRelayError::UnsafePrivatePath),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err(LocalRelayError::Infrastructure),
    }
    fs::create_dir(path).map_err(|_| LocalRelayError::Infrastructure)?;
    set_mode(path, 0o700)
}

fn set_mode(path: &Path, mode: u32) -> Result<(), LocalRelayError> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|_| LocalRelayError::Infrastructure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use remuda_core::{
        AbsoluteGuestPath, AttemptId, LAUNCH_DESCRIPTOR_VERSION_V1, LaunchDescriptor,
        RelayDescriptor, WorkloadSpec,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    fn fixture_root() -> PathBuf {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        PathBuf::from("/private/tmp")
            .join(format!("remuda-relay-{}-{sequence}", std::process::id()))
    }

    fn descriptor(attempt: &str, argv: Vec<String>) -> LaunchDescriptor {
        LaunchDescriptor::new(
            LAUNCH_DESCRIPTOR_VERSION_V1,
            SessionId::parse("ses_local_relay").expect("valid session"),
            AttemptId::parse(attempt).expect("valid attempt"),
            "ghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            10,
            30,
            AbsoluteGuestPath::parse("/Users/admin/remuda").expect("safe workspace"),
            "relay-ses_local_relay".into(),
            WorkloadSpec::new(argv).expect("valid workload"),
            attach_token().verifier(),
            None,
            RelayDescriptor::v1(),
        )
        .expect("valid descriptor")
    }

    fn attach_token() -> AttachToken {
        AttachToken::from_random_bytes([3; 32])
    }

    #[test]
    fn identical_bootstrap_starts_one_child_and_inspect_has_no_start_side_effect() {
        let mut fixture = LocalRelayFixture::new(fixture_root()).expect("private fixture root");
        let descriptor = descriptor("att-local-relay", vec!["/bin/sleep".into(), "60".into()]);
        let started = fixture
            .bootstrap(descriptor.clone())
            .expect("first bootstrap starts child");
        let LocalRelayBootstrapResult::Started { child_pid } = started else {
            panic!("first bootstrap must start a child");
        };
        assert_eq!(
            fixture.inspect(descriptor.session_id()),
            Some(GuestRelayPhase::Ready)
        );
        assert_eq!(
            fixture
                .inspect_evidence(descriptor.session_id())
                .expect("exact relay inspection"),
            RelayInspection {
                session_id: descriptor.session_id().clone(),
                attempt_id: descriptor.attempt_id().clone(),
                relay_identity: descriptor.relay_identity().to_owned(),
                phase: GuestRelayPhase::Ready,
            }
        );
        assert_eq!(
            fixture.bootstrap(descriptor).expect("identical bootstrap"),
            LocalRelayBootstrapResult::Existing { child_pid }
        );
    }

    #[test]
    fn conflicting_bootstrap_preserves_the_original_child_and_private_modes_are_owner_only() {
        let root = fixture_root();
        let mut fixture = LocalRelayFixture::new(root.clone()).expect("private fixture root");
        let original = descriptor("att-local-relay", vec!["/bin/sleep".into(), "60".into()]);
        let LocalRelayBootstrapResult::Started { child_pid } = fixture
            .bootstrap(original.clone())
            .expect("original bootstrap")
        else {
            panic!("original bootstrap starts child");
        };
        let conflict = descriptor("att-conflict", vec!["/bin/sleep".into(), "60".into()]);
        assert_eq!(fixture.bootstrap(conflict), Err(LocalRelayError::Conflict));
        assert_eq!(
            fixture
                .bootstrap(original.clone())
                .expect("original remains"),
            LocalRelayBootstrapResult::Existing { child_pid }
        );
        let session_directory = root.join(original.session_id().as_str());
        let directory_mode = fs::metadata(&session_directory)
            .expect("session directory metadata")
            .permissions()
            .mode()
            & 0o777;
        let socket_mode = fs::metadata(session_directory.join("relay.sock"))
            .expect("socket metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(directory_mode, 0o700);
        assert_eq!(socket_mode, 0o600);
    }

    #[test]
    fn existing_or_symlinked_private_paths_fail_closed() {
        let root = fixture_root();
        fs::create_dir(&root).expect("precreate unsafe root");
        assert!(matches!(
            LocalRelayFixture::new(root),
            Err(LocalRelayError::UnsafePrivatePath)
        ));
    }

    #[test]
    fn sequential_attach_detach_reuses_the_original_child_and_rejects_wrong_or_busy_callers() {
        let mut fixture = LocalRelayFixture::new(fixture_root()).expect("private fixture root");
        let descriptor = descriptor("att-local-relay", vec!["/bin/sleep".into(), "60".into()]);
        let LocalRelayBootstrapResult::Started { child_pid } =
            fixture.bootstrap(descriptor.clone()).expect("start child")
        else {
            panic!("first bootstrap starts child");
        };
        let wrong_attempt = AttemptId::parse("att-local-wrong").expect("valid attempt");
        assert!(matches!(
            fixture.attach(descriptor.session_id(), &wrong_attempt, &attach_token()),
            Err(LocalRelayError::Conflict)
        ));
        assert!(matches!(
            fixture.attach(
                descriptor.session_id(),
                descriptor.attempt_id(),
                &AttachToken::from_random_bytes([4; 32]),
            ),
            Err(LocalRelayError::Unauthorized)
        ));
        assert_eq!(
            fixture.inspect(descriptor.session_id()),
            Some(GuestRelayPhase::Ready),
            "an unauthorized caller must not claim the sequential attachment"
        );
        let attachment = fixture
            .attach(
                descriptor.session_id(),
                descriptor.attempt_id(),
                &attach_token(),
            )
            .expect("exact attach");
        assert_eq!(attachment.child_pid, child_pid);
        assert_eq!(
            fixture.inspect(descriptor.session_id()),
            Some(GuestRelayPhase::Attached)
        );
        assert!(matches!(
            fixture.attach(
                descriptor.session_id(),
                descriptor.attempt_id(),
                &attach_token(),
            ),
            Err(LocalRelayError::AttachBusy)
        ));
        fixture
            .detach(descriptor.session_id())
            .expect("detach returns ready");
        assert_eq!(
            fixture.inspect(descriptor.session_id()),
            Some(GuestRelayPhase::Ready)
        );
        let attachment = fixture
            .attach(
                descriptor.session_id(),
                descriptor.attempt_id(),
                &attach_token(),
            )
            .expect("reconnect existing child");
        assert_eq!(attachment.child_pid, child_pid);
    }

    #[test]
    fn byte_bridge_keeps_cat_alive_across_detach_and_reconnect() {
        let mut fixture = LocalRelayFixture::new(fixture_root()).expect("private fixture root");
        let descriptor = descriptor("att-local-cat", vec!["/bin/cat".into()]);
        let LocalRelayBootstrapResult::Started { child_pid } = fixture
            .bootstrap(descriptor.clone())
            .expect("start cat child")
        else {
            panic!("bootstrap starts cat");
        };
        let mut first = fixture
            .attach(
                descriptor.session_id(),
                descriptor.attempt_id(),
                &attach_token(),
            )
            .expect("first attachment");
        first
            .stream
            .write_all(b"one\0")
            .expect("write first payload");
        let mut first_echo = [0_u8; 4];
        first
            .stream
            .read_exact(&mut first_echo)
            .expect("read first echo");
        assert_eq!(first_echo, *b"one\0");
        fixture
            .detach(descriptor.session_id())
            .expect("detach first client");
        drop(first);

        let mut second = fixture
            .attach(
                descriptor.session_id(),
                descriptor.attempt_id(),
                &attach_token(),
            )
            .expect("second attachment");
        assert_eq!(second.child_pid, child_pid);
        second
            .stream
            .write_all(b"two\xff")
            .expect("write second payload");
        let mut second_echo = [0_u8; 4];
        second
            .stream
            .read_exact(&mut second_echo)
            .expect("read second echo");
        assert_eq!(second_echo, *b"two\xff");
    }

    #[test]
    fn exited_child_becomes_terminal_without_a_second_bootstrap_or_attachment() {
        let mut fixture = LocalRelayFixture::new(fixture_root()).expect("private fixture root");
        let descriptor = descriptor(
            "att-local-exit",
            vec!["/bin/sh".into(), "-c".into(), "read line; exit 17".into()],
        );
        fixture
            .bootstrap(descriptor.clone())
            .expect("workload waits for input");
        let mut attachment = fixture
            .attach(
                descriptor.session_id(),
                descriptor.attempt_id(),
                &attach_token(),
            )
            .expect("attach waiting workload");
        attachment
            .stream
            .write_all(b"exit\n")
            .expect("send workload exit input");

        let phase = (0..100)
            .find_map(|_| {
                let phase = fixture.inspect(descriptor.session_id());
                if phase == Some(GuestRelayPhase::Failed) {
                    Some(phase)
                } else {
                    thread::sleep(Duration::from_millis(5));
                    None
                }
            })
            .expect("workload exit is observed as terminal");
        assert_eq!(phase, Some(GuestRelayPhase::Failed));
        assert_eq!(
            fixture.bootstrap(descriptor.clone()),
            Err(LocalRelayError::ChildExited),
            "an exited immutable descriptor must not start a replacement child"
        );
        assert!(matches!(
            fixture.attach(
                descriptor.session_id(),
                descriptor.attempt_id(),
                &attach_token(),
            ),
            Err(LocalRelayError::ChildExited)
        ));
    }

    #[test]
    fn stop_is_idempotent_and_removes_child_socket_and_private_directory() {
        let root = fixture_root();
        let mut fixture = LocalRelayFixture::new(root.clone()).expect("private fixture root");
        let descriptor = descriptor("att-local-stop", vec!["/bin/sleep".into(), "60".into()]);
        fixture
            .bootstrap(descriptor.clone())
            .expect("start child before stop");
        let directory = root.join(descriptor.session_id().as_str());
        assert!(directory.join("relay.sock").exists());

        fixture.stop(descriptor.session_id()).expect("first stop");
        assert!(!directory.exists());
        assert_eq!(fixture.inspect(descriptor.session_id()), None);
        fixture
            .stop(descriptor.session_id())
            .expect("repeated stop");
    }

    #[test]
    fn stop_private_removal_failure_retains_stopping_state_until_a_retry_proves_absence() {
        let root = fixture_root();
        let mut fixture = LocalRelayFixture::new(root.clone()).expect("private fixture root");
        let descriptor = descriptor(
            "att-local-stop-retry",
            vec!["/bin/sleep".into(), "60".into()],
        );
        fixture
            .bootstrap(descriptor.clone())
            .expect("start child before injected stop failure");
        let directory = root.join(descriptor.session_id().as_str());
        fixture.fail_next_private_removal();

        assert_eq!(
            fixture.stop(descriptor.session_id()),
            Err(LocalRelayError::Infrastructure)
        );
        assert!(
            directory.exists(),
            "failed cleanup retains private evidence"
        );
        assert_eq!(
            fixture.inspect(descriptor.session_id()),
            Some(GuestRelayPhase::Stopping)
        );

        fixture
            .stop(descriptor.session_id())
            .expect("retry removes the reaped child and private directory");
        assert!(!directory.exists());
        assert_eq!(fixture.inspect(descriptor.session_id()), None);
    }
}
