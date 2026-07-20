use super::{SessionStore, StoreError};
use remuda_core::{SessionId, SessionRecord};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// Deterministic shared in-memory store for tests and examples.
#[derive(Clone, Default)]
pub struct MemoryStore {
    records: Arc<Mutex<BTreeMap<SessionId, SessionRecord>>>,
}

impl MemoryStore {
    fn lock(&self) -> Result<MutexGuard<'_, BTreeMap<SessionId, SessionRecord>>, StoreError> {
        self.records
            .lock()
            .map_err(|_| StoreError("session store lock poisoned".into()))
    }
}

impl SessionStore for MemoryStore {
    fn all(&self) -> Result<Vec<SessionRecord>, StoreError> {
        Ok(self.lock()?.values().cloned().collect())
    }

    fn insert(&self, record: SessionRecord) -> Result<(), StoreError> {
        let mut records = self.lock()?;
        if records.contains_key(&record.id) {
            return Err(StoreError("duplicate immutable session attempt".into()));
        }
        records.insert(record.id.clone(), record);
        Ok(())
    }

    fn save(&self, record: SessionRecord) -> Result<(), StoreError> {
        self.lock()?.insert(record.id.clone(), record);
        Ok(())
    }
}
