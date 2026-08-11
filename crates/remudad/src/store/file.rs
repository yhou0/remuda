use super::{SessionStore, StoreError, ensure_immutable_session_fields_match};
use crate::token::generate_attach_token;
use remuda_core::{
    AbsoluteGuestPath, AttachTokenHash, AttemptId, BootstrapDeliveryStatus, BootstrapMetadata,
    DurableLaunch, DurableLaunchStatus, DurableWorkload, SessionId, SessionPhase, SessionRecord,
    WorkloadSpec, WorkspaceRoot,
};
use rustix::process::getuid;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};

/// Dependency-free, atomically rewritten durable store for a single daemon process.
pub struct FileSessionStore {
    path: PathBuf,
    v5_transitional_path: PathBuf,
    v5_path: PathBuf,
    v4_path: PathBuf,
    v3_path: PathBuf,
    v2_path: PathBuf,
    legacy_path: PathBuf,
    write_lock: Mutex<()>,
    #[cfg(test)]
    fail_after_rename: AtomicBool,
    #[cfg(test)]
    fail_before_rename: AtomicBool,
    #[cfg(test)]
    fail_before_temporary_write: AtomicBool,
}

impl FileSessionStore {
    /// Opens the session store in a daemon-owned state directory.
    ///
    /// # Errors
    ///
    /// Returns an error when the state directory cannot be created.
    pub fn open(state_dir: impl AsRef<Path>) -> Result<Self, StoreError> {
        fs::create_dir_all(state_dir.as_ref()).map_err(|error| io_error(&error))?;
        ensure_owned_directory(state_dir.as_ref(), current_uid())?;
        fs::set_permissions(state_dir.as_ref(), fs::Permissions::from_mode(0o700))
            .map_err(|error| io_error(&error))?;
        let store = Self {
            path: state_dir.as_ref().join("sessions.v6"),
            v5_transitional_path: state_dir.as_ref().join("sessions.v5t"),
            v5_path: state_dir.as_ref().join("sessions.v5"),
            v4_path: state_dir.as_ref().join("sessions.v4"),
            v3_path: state_dir.as_ref().join("sessions.v3"),
            v2_path: state_dir.as_ref().join("sessions.v2"),
            legacy_path: state_dir.as_ref().join("sessions.v1"),
            write_lock: Mutex::new(()),
            #[cfg(test)]
            fail_after_rename: AtomicBool::new(false),
            #[cfg(test)]
            fail_before_rename: AtomicBool::new(false),
            #[cfg(test)]
            fail_before_temporary_write: AtomicBool::new(false),
        };
        store.migrate_legacy()?;
        store.remove_stale_temporary()?;
        Self::restrict_existing_file(&store.path)?;
        Self::restrict_existing_file(&store.v5_transitional_path)?;
        Self::restrict_existing_file(&store.v5_path)?;
        Self::restrict_existing_file(&store.v4_path)?;
        Self::restrict_existing_file(&store.v3_path)?;
        Self::restrict_existing_file(&store.v2_path)?;
        Self::restrict_existing_file(&store.legacy_path)?;
        Ok(store)
    }

    fn load(&self) -> Result<BTreeMap<SessionId, SessionRecord>, StoreError> {
        if !self.path.exists() {
            return Ok(BTreeMap::new());
        }
        let contents = fs::read_to_string(&self.path).map_err(|error| io_error(&error))?;
        collect_session_records(contents.lines().map(decode_v6_record))
    }

    fn migrate_legacy(&self) -> Result<(), StoreError> {
        if self.path.exists() {
            return Ok(());
        }
        let Some((source, decode, preserves_attach_verifier)) =
            (if self.v5_transitional_path.exists() {
                Some((
                    &self.v5_transitional_path,
                    decode_v5_transitional_record as fn(&str) -> Result<SessionRecord, StoreError>,
                    true,
                ))
            } else if self.v5_path.exists() {
                Some((
                    &self.v5_path,
                    decode_v5_record as fn(&str) -> Result<SessionRecord, StoreError>,
                    true,
                ))
            } else if self.v4_path.exists() {
                Some((
                    &self.v4_path,
                    decode_v4_record as fn(&str) -> Result<SessionRecord, StoreError>,
                    true,
                ))
            } else if self.v3_path.exists() {
                Some((
                    &self.v3_path,
                    decode_v3_record as fn(&str) -> Result<SessionRecord, StoreError>,
                    false,
                ))
            } else if self.v2_path.exists() {
                Some((
                    &self.v2_path,
                    decode_v2_record as fn(&str) -> Result<SessionRecord, StoreError>,
                    false,
                ))
            } else if self.legacy_path.exists() {
                Some((
                    &self.legacy_path,
                    decode_legacy_record as fn(&str) -> Result<SessionRecord, StoreError>,
                    false,
                ))
            } else {
                None
            })
        else {
            return Ok(());
        };
        let contents = fs::read_to_string(source).map_err(|error| io_error(&error))?;
        let mut records = collect_session_records(contents.lines().map(decode))?;
        if !preserves_attach_verifier {
            for record in records.values_mut() {
                record.attach_token_hash = generate_attach_token().map_err(StoreError)?.verifier();
            }
        }
        self.persist(&records)
    }

    fn persist(&self, records: &BTreeMap<SessionId, SessionRecord>) -> Result<(), StoreError> {
        #[cfg(test)]
        if self
            .fail_before_temporary_write
            .swap(false, Ordering::SeqCst)
        {
            return Err(StoreError(
                "injected failure before session-store temporary write".into(),
            ));
        }
        let temporary = self.temporary_path();
        let mut file = File::options()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temporary)
            .map_err(|error| io_error(&error))?;
        fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))
            .map_err(|error| io_error(&error))?;
        for record in records.values() {
            writeln!(file, "{}", encode_v6_record(record)).map_err(|error| io_error(&error))?;
        }
        #[cfg(test)]
        if self.fail_before_rename.swap(false, Ordering::SeqCst) {
            return Err(StoreError(
                "injected failure before committed session-store rename".into(),
            ));
        }
        file.sync_all().map_err(|error| io_error(&error))?;
        fs::rename(temporary, &self.path).map_err(|error| io_error(&error))?;
        #[cfg(test)]
        if self.fail_after_rename.swap(false, Ordering::SeqCst) {
            return Err(StoreError(
                "injected failure after committed session-store rename".into(),
            ));
        }
        sync_parent_directory(&self.path)
    }

    fn temporary_path(&self) -> PathBuf {
        self.path.with_extension("v6.tmp")
    }

    fn remove_stale_temporary(&self) -> Result<(), StoreError> {
        let temporary = self.temporary_path();
        match fs::symlink_metadata(&temporary) {
            Ok(metadata) if metadata.is_dir() => Err(StoreError(
                "interrupted session-store temporary has an unsafe directory type".into(),
            )),
            Ok(_) => fs::remove_file(&temporary).map_err(|error| io_error(&error)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(io_error(&error)),
        }
    }

    #[cfg(test)]
    fn fail_next_parent_sync_after_rename(&self) {
        self.fail_after_rename.store(true, Ordering::SeqCst);
    }

    #[cfg(test)]
    fn fail_next_file_sync_before_rename(&self) {
        self.fail_before_rename.store(true, Ordering::SeqCst);
    }

    #[cfg(test)]
    fn fail_next_temporary_write(&self) {
        self.fail_before_temporary_write
            .store(true, Ordering::SeqCst);
    }

    fn restrict_existing_file(path: &Path) -> Result<(), StoreError> {
        if path.exists() {
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))
                .map_err(|error| io_error(&error))?;
        }
        Ok(())
    }
}

fn current_uid() -> u32 {
    getuid().as_raw()
}

fn ensure_owned_directory(path: &Path, expected_uid: u32) -> Result<(), StoreError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| io_error(&error))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(StoreError(
            "state directory must be a non-symlink directory".into(),
        ));
    }
    if metadata.uid() != expected_uid {
        return Err(StoreError(
            "state directory is not owned by the daemon user".into(),
        ));
    }
    Ok(())
}

impl SessionStore for FileSessionStore {
    fn all(&self) -> Result<Vec<SessionRecord>, StoreError> {
        self.load().map(|records| records.into_values().collect())
    }

    fn get(&self, id: &SessionId) -> Result<Option<SessionRecord>, StoreError> {
        Ok(self.load()?.remove(id))
    }

    fn insert(&self, record: SessionRecord) -> Result<(), StoreError> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| StoreError("file store lock poisoned".into()))?;
        let mut records = self.load()?;
        if records.contains_key(&record.id) {
            return Err(StoreError("duplicate immutable session attempt".into()));
        }
        if records.values().any(|existing| {
            existing.attempt_id == record.attempt_id
                || existing.idempotency_key == record.idempotency_key
        }) {
            return Err(StoreError("duplicate immutable session identity".into()));
        }
        records.insert(record.id.clone(), record);
        self.persist(&records)
    }

    fn save(&self, record: SessionRecord) -> Result<(), StoreError> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| StoreError("file store lock poisoned".into()))?;
        let mut records = self.load()?;
        if let Some(existing) = records.get(&record.id) {
            ensure_immutable_session_fields_match(existing, &record)?;
        }
        records.insert(record.id.clone(), record);
        self.persist(&records)
    }
}

fn collect_session_records(
    records: impl IntoIterator<Item = Result<SessionRecord, StoreError>>,
) -> Result<BTreeMap<SessionId, SessionRecord>, StoreError> {
    let mut by_id = BTreeMap::new();
    let mut attempt_ids = BTreeSet::new();
    let mut idempotency_keys = BTreeSet::new();
    for record in records {
        let record = record?;
        if by_id.contains_key(&record.id)
            || !attempt_ids.insert(record.attempt_id.clone())
            || !idempotency_keys.insert(record.idempotency_key.clone())
        {
            return Err(StoreError(
                "duplicate immutable session identity in store".into(),
            ));
        }
        by_id.insert(record.id.clone(), record);
    }
    Ok(by_id)
}

fn encode_v6_record(record: &SessionRecord) -> String {
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        record.id,
        record.attempt_id,
        hex_encode(&record.idempotency_key),
        hex_encode(&record.request_fingerprint),
        record.phase.as_str(),
        encode_option(record.provider_resource_id.as_ref()),
        encode_option(record.guest_cwd.as_ref()),
        encode_workspace_root(record.workspace_root.as_ref()),
        hex_encode_bytes(record.attach_token_hash.as_bytes()),
        encode_bootstrap_metadata(record.bootstrap.as_ref()),
        encode_durable_launch(record.durable_launch.as_ref()),
        hex_encode(&record.causation_id)
    )
}

fn decode_v6_record(line: &str) -> Result<SessionRecord, StoreError> {
    let fields: Vec<_> = line.split('\t').collect();
    let [
        id,
        attempt_id,
        idempotency_key,
        fingerprint,
        phase,
        resource,
        cwd,
        workspace_root,
        attach_token_hash,
        bootstrap,
        durable_launch,
        causation,
    ] = fields.as_slice()
    else {
        return Err(StoreError("corrupt session store record shape".into()));
    };
    Ok(SessionRecord {
        id: SessionId::parse(*id).map_err(|_| StoreError("corrupt session ID".into()))?,
        attempt_id: AttemptId::parse(*attempt_id)
            .map_err(|_| StoreError("corrupt immutable attempt ID".into()))?,
        idempotency_key: hex_decode(idempotency_key)?,
        request_fingerprint: hex_decode(fingerprint)?,
        phase: SessionPhase::parse(phase)
            .ok_or_else(|| StoreError("corrupt session phase".into()))?,
        provider_resource_id: decode_option(resource)?,
        guest_cwd: decode_option(cwd)?,
        workspace_root: decode_workspace_root(workspace_root)?,
        attach_token_hash: decode_attach_token_hash(attach_token_hash)?,
        bootstrap: decode_bootstrap_metadata(bootstrap)?,
        durable_launch: decode_durable_launch(durable_launch)?,
        causation_id: hex_decode(causation)?,
    })
}

fn decode_v5_record(line: &str) -> Result<SessionRecord, StoreError> {
    let fields: Vec<_> = line.split('\t').collect();
    let [
        id,
        attempt_id,
        idempotency_key,
        fingerprint,
        phase,
        resource,
        cwd,
        workspace_root,
        attach_token_hash,
        bootstrap,
        causation,
    ] = fields.as_slice()
    else {
        return Err(StoreError("corrupt v5 session store record shape".into()));
    };
    let request_fingerprint = hex_decode(fingerprint)?;
    if v5_fingerprint_declares_workload(&request_fingerprint) {
        return Err(StoreError(
            "v5 declared workload cannot migrate without durable launch facts".into(),
        ));
    }
    Ok(SessionRecord {
        id: SessionId::parse(*id).map_err(|_| StoreError("corrupt session ID".into()))?,
        attempt_id: AttemptId::parse(*attempt_id)
            .map_err(|_| StoreError("corrupt immutable attempt ID".into()))?,
        idempotency_key: hex_decode(idempotency_key)?,
        request_fingerprint,
        phase: SessionPhase::parse(phase)
            .ok_or_else(|| StoreError("corrupt session phase".into()))?,
        provider_resource_id: decode_option(resource)?,
        guest_cwd: decode_option(cwd)?,
        workspace_root: decode_workspace_root(workspace_root)?,
        attach_token_hash: decode_attach_token_hash(attach_token_hash)?,
        bootstrap: decode_bootstrap_metadata(bootstrap)?,
        durable_launch: None,
        causation_id: hex_decode(causation)?,
    })
}

/// Decodes the one-off, explicitly marked v5 transitional shape. Unlike released v5, it carries
/// closed v6-style launch fields and therefore never derives argv from a request fingerprint.
fn decode_v5_transitional_record(line: &str) -> Result<SessionRecord, StoreError> {
    let record = decode_v6_record(line)?;
    if !v5_fingerprint_declares_workload(&record.request_fingerprint) {
        return Err(StoreError(
            "v5 transitional record must declare a workload fingerprint".into(),
        ));
    }
    if !matches!(
        record
            .durable_launch
            .as_ref()
            .map(|launch| &launch.workload),
        Some(DurableWorkload::DeclaredV1(_))
    ) {
        return Err(StoreError(
            "v5 transitional record must include declared durable launch facts".into(),
        ));
    }
    Ok(record)
}

fn decode_v4_record(line: &str) -> Result<SessionRecord, StoreError> {
    let fields: Vec<_> = line.split('\t').collect();
    let [
        id,
        attempt_id,
        idempotency_key,
        fingerprint,
        phase,
        resource,
        cwd,
        workspace_root,
        attach_token_hash,
        causation,
    ] = fields.as_slice()
    else {
        return Err(StoreError("corrupt v4 session store record shape".into()));
    };
    Ok(SessionRecord {
        id: SessionId::parse(*id).map_err(|_| StoreError("corrupt session ID".into()))?,
        attempt_id: AttemptId::parse(*attempt_id)
            .map_err(|_| StoreError("corrupt immutable attempt ID".into()))?,
        idempotency_key: hex_decode(idempotency_key)?,
        request_fingerprint: hex_decode(fingerprint)?,
        phase: SessionPhase::parse(phase)
            .ok_or_else(|| StoreError("corrupt session phase".into()))?,
        provider_resource_id: decode_option(resource)?,
        guest_cwd: decode_option(cwd)?,
        workspace_root: decode_workspace_root(workspace_root)?,
        attach_token_hash: decode_attach_token_hash(attach_token_hash)?,
        bootstrap: None,
        durable_launch: None,
        causation_id: hex_decode(causation)?,
    })
}

fn decode_v3_record(line: &str) -> Result<SessionRecord, StoreError> {
    let fields: Vec<_> = line.split('\t').collect();
    let [
        id,
        attempt_id,
        idempotency_key,
        fingerprint,
        phase,
        resource,
        cwd,
        workspace_root,
        causation,
    ] = fields.as_slice()
    else {
        return Err(StoreError("corrupt v3 session store record shape".into()));
    };
    Ok(SessionRecord {
        id: SessionId::parse(*id).map_err(|_| StoreError("corrupt session ID".into()))?,
        attempt_id: AttemptId::parse(*attempt_id)
            .map_err(|_| StoreError("corrupt immutable attempt ID".into()))?,
        idempotency_key: hex_decode(idempotency_key)?,
        request_fingerprint: hex_decode(fingerprint)?,
        phase: SessionPhase::parse(phase)
            .ok_or_else(|| StoreError("corrupt session phase".into()))?,
        provider_resource_id: decode_option(resource)?,
        guest_cwd: decode_option(cwd)?,
        workspace_root: decode_workspace_root(workspace_root)?,
        attach_token_hash: AttachTokenHash::from_bytes([0; 32]),
        bootstrap: None,
        durable_launch: None,
        causation_id: hex_decode(causation)?,
    })
}

fn decode_v2_record(line: &str) -> Result<SessionRecord, StoreError> {
    let fields: Vec<_> = line.split('\t').collect();
    let [
        id,
        attempt_id,
        idempotency_key,
        fingerprint,
        phase,
        resource,
        cwd,
        causation,
    ] = fields.as_slice()
    else {
        return Err(StoreError("corrupt v2 session store record shape".into()));
    };
    let fingerprint = hex_decode(fingerprint)?;
    Ok(SessionRecord {
        id: SessionId::parse(*id).map_err(|_| StoreError("corrupt session ID".into()))?,
        attempt_id: AttemptId::parse(*attempt_id)
            .map_err(|_| StoreError("corrupt immutable attempt ID".into()))?,
        idempotency_key: hex_decode(idempotency_key)?,
        request_fingerprint: upgrade_v2_fingerprint(&fingerprint),
        phase: SessionPhase::parse(phase)
            .ok_or_else(|| StoreError("corrupt session phase".into()))?,
        provider_resource_id: decode_option(resource)?,
        guest_cwd: decode_option(cwd)?,
        workspace_root: None,
        attach_token_hash: AttachTokenHash::from_bytes([0; 32]),
        bootstrap: None,
        durable_launch: None,
        causation_id: hex_decode(causation)?,
    })
}

fn decode_legacy_record(line: &str) -> Result<SessionRecord, StoreError> {
    let fields: Vec<_> = line.split('\t').collect();
    let [id, phase, resource, cwd, causation] = fields.as_slice() else {
        return Err(StoreError(
            "corrupt legacy session store record shape".into(),
        ));
    };
    let id = SessionId::parse(*id).map_err(|_| StoreError("corrupt legacy session ID".into()))?;
    let attempt_id = AttemptId::parse(format!("att_legacy_{id}"))
        .map_err(|_| StoreError("cannot derive legacy attempt ID".into()))?;
    Ok(SessionRecord {
        id: id.clone(),
        attempt_id,
        idempotency_key: format!("legacy.{id}"),
        request_fingerprint: "legacy-store-v1".into(),
        phase: SessionPhase::parse(phase)
            .ok_or_else(|| StoreError("corrupt legacy session phase".into()))?,
        provider_resource_id: decode_option(resource)?,
        guest_cwd: decode_option(cwd)?,
        workspace_root: None,
        attach_token_hash: AttachTokenHash::from_bytes([0; 32]),
        bootstrap: None,
        durable_launch: None,
        causation_id: hex_decode(causation)?,
    })
}

fn encode_option(value: Option<&String>) -> String {
    value.map_or_else(|| "-".into(), |item| hex_encode(item))
}

fn decode_option(value: &str) -> Result<Option<String>, StoreError> {
    if value == "-" {
        Ok(None)
    } else {
        hex_decode(value).map(Some)
    }
}

fn encode_durable_launch(value: Option<&DurableLaunch>) -> String {
    let Some(launch) = value else {
        return "-".into();
    };
    let workload = match &launch.workload {
        DurableWorkload::LegacyCat => "legacy_cat".into(),
        DurableWorkload::DeclaredV1(workload) => format!(
            "declared_v1:{}",
            workload
                .argv()
                .iter()
                .map(|argument| hex_encode(argument))
                .collect::<Vec<_>>()
                .join(":")
        ),
    };
    format!(
        "{workload};{};{};{};{};{}",
        launch.descriptor_version,
        launch.relay_protocol_version,
        hex_encode(&launch.relay_identity),
        hex_encode(launch.guest_workspace.as_str()),
        launch.status.as_str()
    )
}

fn decode_durable_launch(value: &str) -> Result<Option<DurableLaunch>, StoreError> {
    if value == "-" {
        return Ok(None);
    }
    let fields = value.split(';').collect::<Vec<_>>();
    let [
        workload,
        descriptor_version,
        relay_protocol_version,
        relay_identity,
        guest_workspace,
        status,
    ] = fields.as_slice()
    else {
        return Err(StoreError("corrupt v6 durable launch shape".into()));
    };
    let workload = if *workload == "legacy_cat" {
        DurableWorkload::LegacyCat
    } else if let Some(arguments) = workload.strip_prefix("declared_v1:") {
        let arguments = arguments
            .split(':')
            .map(hex_decode)
            .collect::<Result<Vec<_>, _>>()?;
        DurableWorkload::DeclaredV1(
            WorkloadSpec::new(arguments)
                .map_err(|_| StoreError("corrupt v6 declared workload".into()))?,
        )
    } else {
        return Err(StoreError("corrupt v6 workload kind".into()));
    };
    let status = match *status {
        "not-started" => DurableLaunchStatus::NotStarted,
        "starting" => DurableLaunchStatus::Starting,
        "ready" => DurableLaunchStatus::Ready,
        "terminal" => DurableLaunchStatus::Terminal,
        _ => return Err(StoreError("corrupt v6 relay status".into())),
    };
    DurableLaunch::new(
        workload,
        descriptor_version
            .parse()
            .map_err(|_| StoreError("corrupt v6 descriptor version".into()))?,
        relay_protocol_version
            .parse()
            .map_err(|_| StoreError("corrupt v6 relay version".into()))?,
        hex_decode(relay_identity)?,
        AbsoluteGuestPath::parse(hex_decode(guest_workspace)?)
            .map_err(|_| StoreError("corrupt v6 guest workspace".into()))?,
        status,
    )
    .map(Some)
    .map_err(|_| StoreError("corrupt v6 durable launch".into()))
}

fn encode_workspace_root(value: Option<&WorkspaceRoot>) -> String {
    value.map_or_else(|| "-".into(), |root| hex_encode(root.as_str()))
}

fn decode_workspace_root(value: &str) -> Result<Option<WorkspaceRoot>, StoreError> {
    decode_option(value)?
        .map(WorkspaceRoot::parse)
        .transpose()
        .map_err(|_| StoreError("corrupt workspace root".into()))
}

fn encode_bootstrap_metadata(value: Option<&BootstrapMetadata>) -> String {
    value.map_or_else(
        || "-".into(),
        |metadata| {
            format!(
                "{}:{}:{}:{}",
                hex_encode(&metadata.id),
                metadata.expires_at_epoch_ms,
                hex_encode(metadata.guest_path.as_str()),
                metadata.delivery_status.as_str()
            )
        },
    )
}

fn decode_bootstrap_metadata(value: &str) -> Result<Option<BootstrapMetadata>, StoreError> {
    if value == "-" {
        return Ok(None);
    }
    let fields = value.split(':').collect::<Vec<_>>();
    let [id, expiry, guest_path, status] = fields.as_slice() else {
        return Err(StoreError("corrupt bootstrap metadata".into()));
    };
    let expiry = expiry
        .parse()
        .map_err(|_| StoreError("corrupt bootstrap expiry".into()))?;
    let guest_path = AbsoluteGuestPath::parse(hex_decode(guest_path)?)
        .map_err(|_| StoreError("corrupt bootstrap guest path".into()))?;
    let status = BootstrapDeliveryStatus::parse(status)
        .ok_or_else(|| StoreError("corrupt bootstrap delivery status".into()))?;
    BootstrapMetadata::new(hex_decode(id)?, expiry, guest_path, status)
        .map(Some)
        .map_err(|_| StoreError("corrupt bootstrap metadata".into()))
}

fn upgrade_v2_fingerprint(fingerprint: &str) -> String {
    fingerprint.replacen("\nrelocatable=", "\nworkspace_root=-\nrelocatable=", 1)
}

fn v5_fingerprint_declares_workload(fingerprint: &str) -> bool {
    fingerprint
        .lines()
        .find(|line| line.starts_with("workload="))
        .is_some_and(|line| line != "workload=-")
}

fn hex_encode(value: &str) -> String {
    hex_encode_bytes(value.as_bytes())
}

fn hex_encode_bytes(value: &[u8]) -> String {
    let mut output = String::with_capacity(value.len() * 2);
    for byte in value {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn hex_decode(value: &str) -> Result<String, StoreError> {
    String::from_utf8(hex_decode_bytes(value)?)
        .map_err(|_| StoreError("non UTF-8 session field".into()))
}

fn hex_decode_bytes(value: &str) -> Result<Vec<u8>, StoreError> {
    if value.len() % 2 != 0 {
        return Err(StoreError("corrupt hex value".into()));
    }
    (0..value.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&value[index..index + 2], 16)
                .map_err(|_| StoreError("corrupt hex value".into()))
        })
        .collect::<Result<Vec<_>, _>>()
}

fn decode_attach_token_hash(value: &str) -> Result<AttachTokenHash, StoreError> {
    let bytes: [u8; 32] = hex_decode_bytes(value)?
        .try_into()
        .map_err(|_| StoreError("corrupt attach token verifier".into()))?;
    Ok(AttachTokenHash::from_bytes(bytes))
}

fn io_error(error: &std::io::Error) -> StoreError {
    StoreError(format!("session store I/O error: {error}"))
}

fn sync_parent_directory(path: &Path) -> Result<(), StoreError> {
    let parent = path
        .parent()
        .ok_or_else(|| StoreError("session store path has no parent directory".into()))?;
    File::open(parent)
        .and_then(|directory| directory.sync_all())
        .map_err(|error| io_error(&error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::Path;

    #[test]
    fn record_encoding_round_trips_non_ascii_metadata() {
        let attach_token = remuda_core::AttachToken::from_random_bytes([7; 32]);
        let record = SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-test".into(),
            request_fingerprint: "fingerprint-test".into(),
            phase: SessionPhase::Running,
            provider_resource_id: Some("vm-test".into()),
            guest_cwd: Some("/Users/admin/工作区".into()),
            workspace_root: Some(WorkspaceRoot::parse("/private/workspace").expect("root")),
            attach_token_hash: attach_token.verifier(),
            bootstrap: None,
            durable_launch: None,
            causation_id: "ticket-42".into(),
        };
        let encoded = encode_v6_record(&record);
        assert!(
            !encoded.contains(attach_token.as_str()),
            "the private store may contain only a non-secret verifier"
        );
        assert_eq!(decode_v6_record(&encoded).expect("decode"), record);
    }

    #[test]
    fn v6_store_rejects_duplicate_immutable_identities_instead_of_selecting_one() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-duplicate-identities-{}", SessionId::new()));
        fs::create_dir(&state_dir).expect("create temporary state directory");
        let record = SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-duplicate-identity".into(),
            request_fingerprint: "duplicate-identity".into(),
            phase: SessionPhase::Accepted,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: None,
            attach_token_hash: remuda_core::AttachToken::from_random_bytes([14; 32]).verifier(),
            bootstrap: None,
            durable_launch: None,
            causation_id: "duplicate-identity".into(),
        };
        let mut duplicate_id = record.clone();
        duplicate_id.idempotency_key = "idem-second".into();
        let contents = format!(
            "{}\n{}\n",
            encode_v6_record(&record),
            encode_v6_record(&duplicate_id)
        );
        fs::write(state_dir.join("sessions.v6"), contents).expect("write duplicate v6 records");

        let store = FileSessionStore::open(&state_dir).expect("open duplicate store");
        assert_eq!(
            store.all(),
            Err(StoreError(
                "duplicate immutable session identity in store".into()
            ))
        );

        let mut duplicate_key = record.clone();
        duplicate_key.id = SessionId::new();
        duplicate_key.attempt_id = AttemptId::new();
        assert_eq!(
            collect_session_records([Ok(record), Ok(duplicate_key)]),
            Err(StoreError(
                "duplicate immutable session identity in store".into()
            ))
        );

        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn save_refuses_to_mutate_an_existing_session_identity() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-immutable-save-{}", SessionId::new()));
        let store = FileSessionStore::open(&state_dir).expect("open secure state directory");
        let record = SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-immutable-save".into(),
            request_fingerprint: "immutable-save".into(),
            phase: SessionPhase::Accepted,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: None,
            attach_token_hash: remuda_core::AttachToken::from_random_bytes([15; 32]).verifier(),
            bootstrap: None,
            durable_launch: None,
            causation_id: "immutable-save".into(),
        };
        store.insert(record.clone()).expect("persist record");
        let mut mutated = record.clone();
        mutated.request_fingerprint = "different-immutable-request".into();

        assert_eq!(
            store.save(mutated),
            Err(StoreError("cannot mutate immutable session fields".into()))
        );
        assert_eq!(store.all().expect("read original record"), vec![record]);

        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn frozen_v1_through_v5_store_fixtures_have_stable_checksums_and_migrate_as_legacy() {
        let fixtures = [
            (
                "sessions.v1",
                include_str!("../../tests/fixtures/store/sessions.v1"),
                "d81366ee07f35f4e81f1476f3bfcaf4bf61e9ad7fbcbf40d0f6f849f453c32bc",
                "ses_fixture_v1_0001",
            ),
            (
                "sessions.v2",
                include_str!("../../tests/fixtures/store/sessions.v2"),
                "d8cd893fe50260acfc4e571588c85ac474f36c7443a761a0519910f3c56b587b",
                "ses_fixture_v2_0001",
            ),
            (
                "sessions.v3",
                include_str!("../../tests/fixtures/store/sessions.v3"),
                "944810dcd4f36c521520eb8ababab5f11f035df95e745b57fce14b0a62ca0af8",
                "ses_fixture_v3_0001",
            ),
            (
                "sessions.v4",
                include_str!("../../tests/fixtures/store/sessions.v4"),
                "e10055a28cbb26d2a575149be4138886bb2273bcd8a3a9031902a3e060542e03",
                "ses_fixture_v4_0001",
            ),
            (
                "sessions.v5",
                include_str!("../../tests/fixtures/store/sessions.v5"),
                "5e9e9d1357c7e3e13b83b515afd79947f86b2bc31f48296c311d2480ac43aec2",
                "ses_fixture_v5_0001",
            ),
        ];
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");

        for (source_name, contents, checksum, expected_id) in fixtures {
            assert_eq!(format!("{:x}", Sha256::digest(contents)), checksum);
            let state_dir = workspace_root
                .join("target")
                .join(format!("frozen-{source_name}-{}", SessionId::new()));
            fs::create_dir(&state_dir).expect("create temporary state directory");
            fs::write(state_dir.join(source_name), contents).expect("write frozen source fixture");

            let store = FileSessionStore::open(&state_dir).expect("migrate frozen source fixture");
            let records = store.all().expect("read migrated frozen fixture");

            assert_eq!(records.len(), 1);
            assert_eq!(records[0].id.as_str(), expected_id);
            assert_eq!(records[0].durable_launch, None);
            assert!(state_dir.join("sessions.v6").exists());

            fs::remove_dir_all(state_dir).expect("remove temporary state directory");
        }
    }

    #[test]
    fn frozen_v5t_fixture_migrates_declared_facts_without_fingerprint_argv_parsing() {
        let contents = include_str!("../../tests/fixtures/store/sessions.v5t");
        assert_eq!(
            format!("{:x}", Sha256::digest(contents)),
            "126a866d5930f9476da366598dec4bcf771a5710c252674622f7879c887e0ae3"
        );
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("frozen-sessions-v5t-{}", SessionId::new()));
        fs::create_dir(&state_dir).expect("create temporary state directory");
        fs::write(state_dir.join("sessions.v5t"), contents)
            .expect("write frozen transitional source fixture");

        let store =
            FileSessionStore::open(&state_dir).expect("migrate frozen transitional fixture");
        let records = store.all().expect("read migrated transitional fixture");

        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id.as_str(), "ses_fixture_v5t_0001");
        assert!(matches!(
            records[0].durable_launch.as_ref().map(|launch| &launch.workload),
            Some(DurableWorkload::DeclaredV1(workload))
                if workload.argv() == ["/usr/bin/fixture", "--v5t"]
        ));
        assert!(state_dir.join("sessions.v6").exists());
        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn v5t_rejects_missing_structured_launch_facts_or_workload_fingerprint() {
        let mut record = SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-v5t-negative".into(),
            request_fingerprint: "attempt=att-v5t-negative\nworkload=/usr/bin/fixture".into(),
            phase: SessionPhase::Running,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: None,
            attach_token_hash: remuda_core::AttachToken::from_random_bytes([30; 32]).verifier(),
            bootstrap: None,
            durable_launch: None,
            causation_id: "v5t-negative".into(),
        };
        assert_eq!(
            decode_v5_transitional_record(&encode_v6_record(&record)),
            Err(StoreError(
                "v5 transitional record must include declared durable launch facts".into()
            ))
        );

        record.durable_launch = Some(
            DurableLaunch::new(
                DurableWorkload::DeclaredV1(
                    WorkloadSpec::new(vec!["/usr/bin/fixture".into()]).expect("valid workload"),
                ),
                1,
                1,
                "relay-v5t-negative".into(),
                AbsoluteGuestPath::parse("/Users/admin/remuda").expect("workspace"),
                DurableLaunchStatus::Ready,
            )
            .expect("durable launch"),
        );
        record.request_fingerprint = "attempt=att-v5t-negative".into();
        assert_eq!(
            decode_v5_transitional_record(&encode_v6_record(&record)),
            Err(StoreError(
                "v5 transitional record must declare a workload fingerprint".into()
            ))
        );
    }

    #[test]
    fn durable_bootstrap_metadata_never_serializes_the_payload() {
        let marker = b"seeded-bootstrap-marker-must-not-persist".to_vec();
        let bootstrap = remuda_core::BootstrapSecret::new(
            "bootstrap-store-test",
            1,
            AbsoluteGuestPath::parse("/private/remuda/bootstrap").expect("safe guest path"),
            marker.clone(),
        )
        .expect("bounded bootstrap");
        let record = SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-bootstrap-store".into(),
            request_fingerprint: "bootstrap-metadata-only".into(),
            phase: SessionPhase::Booting,
            provider_resource_id: Some("mock-bootstrap".into()),
            guest_cwd: Some("/workspace".into()),
            workspace_root: None,
            attach_token_hash: remuda_core::AttachToken::from_random_bytes([5; 32]).verifier(),
            bootstrap: Some(bootstrap.metadata()),
            durable_launch: None,
            causation_id: "bootstrap-store-test".into(),
        };

        let encoded = encode_v6_record(&record);
        assert!(!encoded.contains("seeded-bootstrap-marker-must-not-persist"));
        assert_eq!(decode_v6_record(&encoded).expect("decode"), record);
    }

    #[test]
    fn v6_round_trips_exact_declared_workload_without_shell_reconstruction() {
        let durable_launch = DurableLaunch::new(
            DurableWorkload::DeclaredV1(
                WorkloadSpec::new(vec![
                    "/usr/local/bin/remuda-fixture".into(),
                    "--label=hello world;not-a-field".into(),
                ])
                .expect("valid declared argv"),
            ),
            1,
            1,
            "relay-v6-fixture".into(),
            AbsoluteGuestPath::parse("/Users/admin/remuda workspace").expect("workspace"),
            DurableLaunchStatus::Ready,
        )
        .expect("durable launch");
        let record = SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-v6-declared".into(),
            request_fingerprint: "must-not-reconstruct-argv".into(),
            phase: SessionPhase::Running,
            provider_resource_id: Some("vm-v6".into()),
            guest_cwd: None,
            workspace_root: None,
            attach_token_hash: remuda_core::AttachToken::from_random_bytes([6; 32]).verifier(),
            bootstrap: None,
            durable_launch: Some(durable_launch),
            causation_id: "v6-declared".into(),
        };

        let encoded = encode_v6_record(&record);
        assert!(!encoded.contains("--label=hello world;not-a-field"));
        assert_eq!(decode_v6_record(&encoded).expect("decode"), record);
    }

    #[test]
    fn opening_a_v1_store_migrates_legacy_records_without_losing_them() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-migration-{}", SessionId::new()));
        fs::create_dir(&state_dir).expect("create temporary state directory");
        let legacy_id = SessionId::new();
        let legacy_record = format!(
            "{legacy_id}\trunning\t-\t-\t{}\n",
            hex_encode("legacy-causation")
        );
        fs::write(state_dir.join("sessions.v1"), legacy_record)
            .expect("write legacy store fixture");

        let store = FileSessionStore::open(&state_dir).expect("migrate legacy store");
        let records = store.all().expect("read migrated records");

        assert!(state_dir.join("sessions.v1").exists());
        assert!(state_dir.join("sessions.v6").exists());
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id, legacy_id);
        assert!(records[0].attempt_id.as_str().starts_with("att_legacy_"));
        assert_eq!(
            records[0].idempotency_key,
            format!("legacy.{}", records[0].id)
        );
        assert_eq!(records[0].phase, SessionPhase::Running);

        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn opening_a_v2_store_preserves_idempotency_and_adds_no_workspace_authority() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-v2-migration-{}", SessionId::new()));
        fs::create_dir(&state_dir).expect("create temporary state directory");
        let id = SessionId::new();
        let attempt_id = AttemptId::new();
        let v2_record = format!(
            "{id}\t{attempt_id}\t{}\t{}\tbooting\t-\t-\t{}\n",
            hex_encode("idem-v2"),
            hex_encode(&format!(
                "attempt={attempt_id}\nimage=ghcr.io/acme/macos@sha256:abc\ncapabilities=os=darwin\nrelocatable=false"
            )),
            hex_encode("legacy-v2-causation")
        );
        fs::write(state_dir.join("sessions.v2"), v2_record).expect("write v2 store fixture");

        let store = FileSessionStore::open(&state_dir).expect("migrate v2 store");
        let records = store.all().expect("read v4 records");

        assert!(state_dir.join("sessions.v2").exists());
        assert!(state_dir.join("sessions.v6").exists());
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id, id);
        assert_eq!(records[0].workspace_root, None);
        assert!(
            records[0]
                .request_fingerprint
                .contains("\nworkspace_root=-\nrelocatable=false")
        );

        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn opening_a_v3_store_preserves_authority_and_creates_a_non_secret_v5_verifier() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-v3-migration-{}", SessionId::new()));
        fs::create_dir(&state_dir).expect("create temporary state directory");
        let id = SessionId::new();
        let attempt_id = AttemptId::new();
        let v3_record = format!(
            "{id}\t{attempt_id}\t{}\t{}\trunning\t{}\t{}\t{}\t{}\n",
            hex_encode("idem-v3"),
            hex_encode("fingerprint-v3"),
            hex_encode("vm-v3"),
            hex_encode("/workspace-v3"),
            hex_encode("/private/workspace-v3"),
            hex_encode("legacy-v3-causation")
        );
        fs::write(state_dir.join("sessions.v3"), v3_record).expect("write v3 store fixture");

        let store = FileSessionStore::open(&state_dir).expect("migrate v3 store");
        let records = store.all().expect("read v5 records");

        assert!(state_dir.join("sessions.v3").exists());
        assert!(state_dir.join("sessions.v6").exists());
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id, id);
        assert_eq!(
            records[0]
                .workspace_root
                .as_ref()
                .map(WorkspaceRoot::as_str),
            Some("/private/workspace-v3")
        );
        assert_ne!(
            records[0].attach_token_hash,
            AttachTokenHash::from_bytes([0; 32])
        );

        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn opening_a_v4_store_preserves_the_attach_verifier_without_creating_bootstrap_state() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-v4-migration-{}", SessionId::new()));
        fs::create_dir(&state_dir).expect("create temporary state directory");
        let id = SessionId::new();
        let attempt_id = AttemptId::new();
        let token_hash = remuda_core::AttachToken::from_random_bytes([4; 32]).verifier();
        let v4_record = format!(
            "{id}\t{attempt_id}\t{}\t{}\tbooting\t{}\t{}\t{}\t{}\t{}\n",
            hex_encode("idem-v4"),
            hex_encode("fingerprint-v4"),
            hex_encode("vm-v4"),
            hex_encode("/workspace-v4"),
            hex_encode("/private/workspace-v4"),
            hex_encode_bytes(token_hash.as_bytes()),
            hex_encode("legacy-v4-causation")
        );
        fs::write(state_dir.join("sessions.v4"), v4_record).expect("write v4 store fixture");

        let store = FileSessionStore::open(&state_dir).expect("migrate v4 store");
        let records = store.all().expect("read v5 records");

        assert!(state_dir.join("sessions.v4").exists());
        assert!(state_dir.join("sessions.v6").exists());
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id, id);
        assert_eq!(records[0].attach_token_hash, token_hash);
        assert_eq!(records[0].bootstrap, None);

        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn opening_a_v5_store_preserves_legacy_semantics_and_writes_v6() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-v5-migration-{}", SessionId::new()));
        fs::create_dir(&state_dir).expect("create temporary state directory");
        let id = SessionId::new();
        let attempt_id = AttemptId::new();
        let token_hash = remuda_core::AttachToken::from_random_bytes([9; 32]).verifier();
        let v5_record = format!(
            "{id}\t{attempt_id}\t{}\t{}\trunning\t{}\t{}\t{}\t{}\t-\t{}\n",
            hex_encode("idem-v5"),
            hex_encode("fingerprint-v5"),
            hex_encode("vm-v5"),
            hex_encode("/workspace-v5"),
            hex_encode("/private/workspace-v5"),
            hex_encode_bytes(token_hash.as_bytes()),
            hex_encode("legacy-v5-causation")
        );
        fs::write(state_dir.join("sessions.v5"), v5_record).expect("write v5 store fixture");

        let store = FileSessionStore::open(&state_dir).expect("migrate v5 store");
        let records = store.all().expect("read v6 records");

        assert!(state_dir.join("sessions.v5").exists());
        assert!(state_dir.join("sessions.v6").exists());
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id, id);
        assert_eq!(records[0].attach_token_hash, token_hash);
        assert_eq!(records[0].durable_launch, None);

        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn v5_declared_workload_fingerprint_fails_closed_without_parsing_argv() {
        let id = SessionId::new();
        let attempt_id = AttemptId::new();
        let token_hash = remuda_core::AttachToken::from_random_bytes([10; 32]).verifier();
        let v5_record = format!(
            "{id}\t{attempt_id}\t{}\t{}\trunning\t-\t-\t-\t{}\t-\t{}",
            hex_encode("idem-v5-declared"),
            hex_encode("attempt={attempt_id}\nworkload=/usr/local/bin/unsafe-legacy"),
            hex_encode_bytes(token_hash.as_bytes()),
            hex_encode("v5-declared-causation")
        );

        assert_eq!(
            decode_v5_record(&v5_record),
            Err(StoreError(
                "v5 declared workload cannot migrate without durable launch facts".into()
            ))
        );
    }

    #[test]
    fn v6_rejects_unknown_or_malformed_durable_workload_fields() {
        let record = SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-v6-invalid".into(),
            request_fingerprint: "v6-invalid".into(),
            phase: SessionPhase::Accepted,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: None,
            attach_token_hash: remuda_core::AttachToken::from_random_bytes([11; 32]).verifier(),
            bootstrap: None,
            durable_launch: None,
            causation_id: "v6-invalid".into(),
        };
        let mut fields = encode_v6_record(&record)
            .split('\t')
            .map(str::to_owned)
            .collect::<Vec<_>>();

        fields[10] = "unknown;1;1;72656c6179;2f55736572732f61646d696e;ready".into();
        assert!(decode_v6_record(&fields.join("\t")).is_err());

        fields[10] = "declared_v1:;1;1;72656c6179;2f55736572732f61646d696e;ready".into();
        assert!(decode_v6_record(&fields.join("\t")).is_err());
    }

    #[test]
    fn interrupted_v5_migration_overwrites_the_uncommitted_v6_temp_file() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-v5-temp-recovery-{}", SessionId::new()));
        fs::create_dir(&state_dir).expect("create temporary state directory");
        let id = SessionId::new();
        let attempt_id = AttemptId::new();
        let token_hash = remuda_core::AttachToken::from_random_bytes([12; 32]).verifier();
        let v5_record = format!(
            "{id}\t{attempt_id}\t{}\t{}\trunning\t-\t-\t-\t{}\t-\t{}\n",
            hex_encode("idem-v5-temp"),
            hex_encode("fingerprint-v5-temp"),
            hex_encode_bytes(token_hash.as_bytes()),
            hex_encode("v5-temp-causation")
        );
        fs::write(state_dir.join("sessions.v5"), v5_record).expect("write v5 source");
        fs::write(state_dir.join("sessions.v6.tmp"), "interrupted-store-write")
            .expect("write interrupted target");

        let store = FileSessionStore::open(&state_dir).expect("recover migration from v5 source");
        let records = store.all().expect("read recovered v6 record");

        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id, id);
        assert_eq!(records[0].attach_token_hash, token_hash);
        assert!(!state_dir.join("sessions.v6.tmp").exists());

        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn committed_v6_target_wins_over_an_old_v5_source() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-v6-target-wins-{}", SessionId::new()));
        fs::create_dir(&state_dir).expect("create temporary state directory");
        let record = SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-v6-committed".into(),
            request_fingerprint: "v6-committed".into(),
            phase: SessionPhase::Running,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: None,
            attach_token_hash: remuda_core::AttachToken::from_random_bytes([13; 32]).verifier(),
            bootstrap: None,
            durable_launch: None,
            causation_id: "v6-committed".into(),
        };
        fs::write(
            state_dir.join("sessions.v6"),
            format!("{}\n", encode_v6_record(&record)),
        )
        .expect("write committed v6 target");
        fs::write(state_dir.join("sessions.v5"), "corrupt stale source")
            .expect("write stale v5 source");

        let store = FileSessionStore::open(&state_dir).expect("prefer committed v6 target");
        assert_eq!(store.all().expect("read committed v6 target"), vec![record]);

        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn committed_v6_target_removes_an_uncommitted_stale_temporary() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-v6-stale-temp-{}", SessionId::new()));
        fs::create_dir(&state_dir).expect("create temporary state directory");
        let record = SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-v6-stale-temp".into(),
            request_fingerprint: "v6-stale-temp".into(),
            phase: SessionPhase::Running,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: None,
            attach_token_hash: remuda_core::AttachToken::from_random_bytes([14; 32]).verifier(),
            bootstrap: None,
            durable_launch: None,
            causation_id: "v6-stale-temp".into(),
        };
        fs::write(
            state_dir.join("sessions.v6"),
            format!("{}\n", encode_v6_record(&record)),
        )
        .expect("write committed v6 target");
        fs::write(
            state_dir.join("sessions.v6.tmp"),
            "uncommitted partial state",
        )
        .expect("write stale temporary");

        let store = FileSessionStore::open(&state_dir).expect("open committed v6 target");

        assert_eq!(store.all().expect("read committed v6 target"), vec![record]);
        assert!(
            !state_dir.join("sessions.v6.tmp").exists(),
            "an uncommitted temporary must not survive a successful restart"
        );
        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn recovery_refuses_an_unsafe_temporary_directory() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-v6-unsafe-temp-{}", SessionId::new()));
        fs::create_dir(&state_dir).expect("create temporary state directory");
        let record = SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-v6-unsafe-temp".into(),
            request_fingerprint: "v6-unsafe-temp".into(),
            phase: SessionPhase::Running,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: None,
            attach_token_hash: remuda_core::AttachToken::from_random_bytes([15; 32]).verifier(),
            bootstrap: None,
            durable_launch: None,
            causation_id: "v6-unsafe-temp".into(),
        };
        fs::write(
            state_dir.join("sessions.v6"),
            format!("{}\n", encode_v6_record(&record)),
        )
        .expect("write committed v6 target");
        fs::create_dir(state_dir.join("sessions.v6.tmp")).expect("create unsafe temporary");

        assert!(matches!(
            FileSessionStore::open(&state_dir),
            Err(StoreError(evidence)) if evidence == "interrupted session-store temporary has an unsafe directory type"
        ));
        assert!(state_dir.join("sessions.v6.tmp").is_dir());
        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn post_rename_parent_sync_failure_recovers_the_committed_v6_record_on_reopen() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-post-rename-failure-{}", SessionId::new()));
        let store = FileSessionStore::open(&state_dir).expect("open store");
        let mut record = SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-post-rename-failure".into(),
            request_fingerprint: "post-rename-failure".into(),
            phase: SessionPhase::Accepted,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: None,
            attach_token_hash: remuda_core::AttachToken::from_random_bytes([27; 32]).verifier(),
            bootstrap: None,
            durable_launch: None,
            causation_id: "post-rename-failure".into(),
        };
        store
            .insert(record.clone())
            .expect("persist accepted record");
        record.phase = SessionPhase::Provisioning;
        store.fail_next_parent_sync_after_rename();

        assert_eq!(
            store.save(record.clone()),
            Err(StoreError(
                "injected failure after committed session-store rename".into()
            ))
        );
        let reopened = FileSessionStore::open(&state_dir).expect("reopen committed target");
        assert_eq!(reopened.all().expect("read committed target"), vec![record]);
        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn pre_rename_file_sync_failure_retains_the_old_record_and_discards_the_temporary_on_reopen() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-pre-rename-failure-{}", SessionId::new()));
        let store = FileSessionStore::open(&state_dir).expect("open store");
        let mut accepted = SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-pre-rename-failure".into(),
            request_fingerprint: "pre-rename-failure".into(),
            phase: SessionPhase::Accepted,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: None,
            attach_token_hash: remuda_core::AttachToken::from_random_bytes([28; 32]).verifier(),
            bootstrap: None,
            durable_launch: None,
            causation_id: "pre-rename-failure".into(),
        };
        store
            .insert(accepted.clone())
            .expect("persist accepted record");
        accepted.phase = SessionPhase::Provisioning;
        store.fail_next_file_sync_before_rename();

        assert_eq!(
            store.save(accepted.clone()),
            Err(StoreError(
                "injected failure before committed session-store rename".into()
            ))
        );
        let mut expected = accepted;
        expected.phase = SessionPhase::Accepted;
        let reopened = FileSessionStore::open(&state_dir).expect("reopen old committed target");
        assert_eq!(reopened.all().expect("read old target"), vec![expected]);
        assert!(!state_dir.join("sessions.v6.tmp").exists());
        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn pre_write_failure_retains_the_old_record_without_creating_a_temporary_on_reopen() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-pre-write-failure-{}", SessionId::new()));
        let store = FileSessionStore::open(&state_dir).expect("open store");
        let mut accepted = SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-pre-write-failure".into(),
            request_fingerprint: "pre-write-failure".into(),
            phase: SessionPhase::Accepted,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: None,
            attach_token_hash: remuda_core::AttachToken::from_random_bytes([29; 32]).verifier(),
            bootstrap: None,
            durable_launch: None,
            causation_id: "pre-write-failure".into(),
        };
        store
            .insert(accepted.clone())
            .expect("persist accepted record");
        accepted.phase = SessionPhase::Provisioning;
        store.fail_next_temporary_write();

        assert_eq!(
            store.save(accepted.clone()),
            Err(StoreError(
                "injected failure before session-store temporary write".into()
            ))
        );
        let mut expected = accepted;
        expected.phase = SessionPhase::Accepted;
        let reopened = FileSessionStore::open(&state_dir).expect("reopen old committed target");
        assert_eq!(reopened.all().expect("read old target"), vec![expected]);
        assert!(!state_dir.join("sessions.v6.tmp").exists());
        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn state_directory_and_current_store_file_are_owner_only() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-permissions-{}", SessionId::new()));
        let store = FileSessionStore::open(&state_dir).expect("open secure state directory");
        store
            .insert(SessionRecord {
                id: SessionId::new(),
                attempt_id: AttemptId::new(),
                idempotency_key: "idem-permissions".into(),
                request_fingerprint: "permissions-test".into(),
                phase: SessionPhase::Accepted,
                provider_resource_id: None,
                guest_cwd: None,
                workspace_root: None,
                attach_token_hash: remuda_core::AttachToken::from_random_bytes([8; 32]).verifier(),
                bootstrap: None,
                durable_launch: None,
                causation_id: "test".into(),
            })
            .expect("persist current record");

        assert_eq!(
            fs::metadata(&state_dir)
                .expect("read state directory metadata")
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(state_dir.join("sessions.v6"))
                .expect("read current store metadata")
                .permissions()
                .mode()
                & 0o777,
            0o600
        );

        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn owner_check_rejects_an_unexpected_directory_uid_without_modifying_the_directory() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let state_dir = workspace_root
            .join("target")
            .join(format!("store-owner-check-{}", SessionId::new()));
        fs::create_dir(&state_dir).expect("create temporary state directory");
        let actual_uid = fs::metadata(&state_dir)
            .expect("read directory metadata")
            .uid();
        let unexpected_uid = actual_uid.wrapping_add(1);

        assert_eq!(
            ensure_owned_directory(&state_dir, unexpected_uid),
            Err(StoreError(
                "state directory is not owned by the daemon user".into()
            ))
        );

        fs::remove_dir_all(state_dir).expect("remove temporary state directory");
    }

    #[test]
    fn opening_through_a_state_directory_symlink_fails_before_creating_a_store_file() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let target = workspace_root
            .join("target")
            .join(format!("store-real-directory-{}", SessionId::new()));
        let link = workspace_root
            .join("target")
            .join(format!("store-symlink-directory-{}", SessionId::new()));
        fs::create_dir(&target).expect("create target directory");
        symlink(&target, &link).expect("create state directory symlink");

        let error = match FileSessionStore::open(&link) {
            Ok(_) => panic!("symlink state directory must fail"),
            Err(error) => error,
        };
        assert_eq!(error.0, "state directory must be a non-symlink directory");
        assert!(!target.join("sessions.v4").exists());

        fs::remove_file(link).expect("remove state directory symlink");
        fs::remove_dir_all(target).expect("remove target directory");
    }
}
