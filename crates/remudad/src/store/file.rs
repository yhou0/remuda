use super::{SessionStore, StoreError};
use remuda_core::{AttemptId, SessionId, SessionPhase, SessionRecord, WorkspaceRoot};
use rustix::process::getuid;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Dependency-free, atomically rewritten durable store for a single daemon process.
pub struct FileSessionStore {
    path: PathBuf,
    v2_path: PathBuf,
    legacy_path: PathBuf,
    write_lock: Mutex<()>,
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
            path: state_dir.as_ref().join("sessions.v3"),
            v2_path: state_dir.as_ref().join("sessions.v2"),
            legacy_path: state_dir.as_ref().join("sessions.v1"),
            write_lock: Mutex::new(()),
        };
        store.migrate_legacy()?;
        Self::restrict_existing_file(&store.path)?;
        Self::restrict_existing_file(&store.v2_path)?;
        Self::restrict_existing_file(&store.legacy_path)?;
        Ok(store)
    }

    fn load(&self) -> Result<BTreeMap<SessionId, SessionRecord>, StoreError> {
        if !self.path.exists() {
            return Ok(BTreeMap::new());
        }
        let contents = fs::read_to_string(&self.path).map_err(|error| io_error(&error))?;
        contents
            .lines()
            .map(decode_record)
            .map(|result| result.map(|record| (record.id.clone(), record)))
            .collect()
    }

    fn migrate_legacy(&self) -> Result<(), StoreError> {
        if self.path.exists() {
            return Ok(());
        }
        let Some((source, decode)) = (if self.v2_path.exists() {
            Some((
                &self.v2_path,
                decode_v2_record as fn(&str) -> Result<SessionRecord, StoreError>,
            ))
        } else if self.legacy_path.exists() {
            Some((
                &self.legacy_path,
                decode_legacy_record as fn(&str) -> Result<SessionRecord, StoreError>,
            ))
        } else {
            None
        }) else {
            return Ok(());
        };
        let contents = fs::read_to_string(source).map_err(|error| io_error(&error))?;
        let records = contents
            .lines()
            .map(decode)
            .map(|result| result.map(|record| (record.id.clone(), record)))
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        self.persist(&records)
    }

    fn persist(&self, records: &BTreeMap<SessionId, SessionRecord>) -> Result<(), StoreError> {
        let temporary = self.path.with_extension("v3.tmp");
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
            writeln!(file, "{}", encode_record(record)).map_err(|error| io_error(&error))?;
        }
        file.sync_all().map_err(|error| io_error(&error))?;
        fs::rename(temporary, &self.path).map_err(|error| io_error(&error))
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

    fn insert(&self, record: SessionRecord) -> Result<(), StoreError> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| StoreError("file store lock poisoned".into()))?;
        let mut records = self.load()?;
        if records.contains_key(&record.id) {
            return Err(StoreError("duplicate immutable session attempt".into()));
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
        records.insert(record.id.clone(), record);
        self.persist(&records)
    }
}

fn encode_record(record: &SessionRecord) -> String {
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        record.id,
        record.attempt_id,
        hex_encode(&record.idempotency_key),
        hex_encode(&record.request_fingerprint),
        record.phase.as_str(),
        encode_option(record.provider_resource_id.as_ref()),
        encode_option(record.guest_cwd.as_ref()),
        encode_workspace_root(record.workspace_root.as_ref()),
        hex_encode(&record.causation_id)
    )
}

fn decode_record(line: &str) -> Result<SessionRecord, StoreError> {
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

fn encode_workspace_root(value: Option<&WorkspaceRoot>) -> String {
    value.map_or_else(|| "-".into(), |root| hex_encode(root.as_str()))
}

fn decode_workspace_root(value: &str) -> Result<Option<WorkspaceRoot>, StoreError> {
    decode_option(value)?
        .map(WorkspaceRoot::parse)
        .transpose()
        .map_err(|_| StoreError("corrupt workspace root".into()))
}

fn upgrade_v2_fingerprint(fingerprint: &str) -> String {
    fingerprint.replacen("\nrelocatable=", "\nworkspace_root=-\nrelocatable=", 1)
}

fn hex_encode(value: &str) -> String {
    let mut output = String::with_capacity(value.len() * 2);
    for byte in value.as_bytes() {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn hex_decode(value: &str) -> Result<String, StoreError> {
    if value.len() % 2 != 0 {
        return Err(StoreError("corrupt hex value".into()));
    }
    let bytes = (0..value.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&value[index..index + 2], 16)
                .map_err(|_| StoreError("corrupt hex value".into()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    String::from_utf8(bytes).map_err(|_| StoreError("non UTF-8 session field".into()))
}

fn io_error(error: &std::io::Error) -> StoreError {
    StoreError(format!("session store I/O error: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::Path;

    #[test]
    fn record_encoding_round_trips_non_ascii_metadata() {
        let record = SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-test".into(),
            request_fingerprint: "fingerprint-test".into(),
            phase: SessionPhase::Running,
            provider_resource_id: Some("vm-test".into()),
            guest_cwd: Some("/Users/admin/工作区".into()),
            workspace_root: Some(WorkspaceRoot::parse("/private/workspace").expect("root")),
            causation_id: "ticket-42".into(),
        };
        assert_eq!(
            decode_record(&encode_record(&record)).expect("decode"),
            record
        );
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
        assert!(state_dir.join("sessions.v3").exists());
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
        let records = store.all().expect("read v3 records");

        assert!(state_dir.join("sessions.v2").exists());
        assert!(state_dir.join("sessions.v3").exists());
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
            fs::metadata(state_dir.join("sessions.v3"))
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
        assert!(!target.join("sessions.v3").exists());

        fs::remove_file(link).expect("remove state directory symlink");
        fs::remove_dir_all(target).expect("remove target directory");
    }
}
