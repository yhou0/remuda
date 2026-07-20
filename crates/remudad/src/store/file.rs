use super::{SessionStore, StoreError};
use remuda_core::{SessionId, SessionPhase, SessionRecord};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Dependency-free, atomically rewritten durable store for a single daemon process.
pub struct FileSessionStore {
    path: PathBuf,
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
        Ok(Self {
            path: state_dir.as_ref().join("sessions.v1"),
            write_lock: Mutex::new(()),
        })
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

    fn persist(&self, records: &BTreeMap<SessionId, SessionRecord>) -> Result<(), StoreError> {
        let temporary = self.path.with_extension("v1.tmp");
        let mut file = File::create(&temporary).map_err(|error| io_error(&error))?;
        for record in records.values() {
            writeln!(file, "{}", encode_record(record)).map_err(|error| io_error(&error))?;
        }
        file.sync_all().map_err(|error| io_error(&error))?;
        fs::rename(temporary, &self.path).map_err(|error| io_error(&error))
    }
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
        "{}\t{}\t{}\t{}\t{}",
        record.id,
        record.phase.as_str(),
        encode_option(record.provider_resource_id.as_ref()),
        encode_option(record.guest_cwd.as_ref()),
        hex_encode(&record.causation_id)
    )
}

fn decode_record(line: &str) -> Result<SessionRecord, StoreError> {
    let fields: Vec<_> = line.split('\t').collect();
    let [id, phase, resource, cwd, causation] = fields.as_slice() else {
        return Err(StoreError("corrupt session store record shape".into()));
    };
    Ok(SessionRecord {
        id: SessionId::parse(*id).map_err(|_| StoreError("corrupt session ID".into()))?,
        phase: SessionPhase::parse(phase)
            .ok_or_else(|| StoreError("corrupt session phase".into()))?,
        provider_resource_id: decode_option(resource)?,
        guest_cwd: decode_option(cwd)?,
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

    #[test]
    fn record_encoding_round_trips_non_ascii_metadata() {
        let record = SessionRecord {
            id: SessionId::new(),
            phase: SessionPhase::Running,
            provider_resource_id: Some("vm-test".into()),
            guest_cwd: Some("/Users/admin/工作区".into()),
            causation_id: "ticket-42".into(),
        };
        assert_eq!(
            decode_record(&encode_record(&record)).expect("decode"),
            record
        );
    }
}
