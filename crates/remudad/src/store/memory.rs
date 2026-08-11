use super::{SessionStore, StoreError, ensure_immutable_session_fields_match};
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

    fn get(&self, id: &SessionId) -> Result<Option<SessionRecord>, StoreError> {
        Ok(self.lock()?.get(id).cloned())
    }

    fn insert(&self, record: SessionRecord) -> Result<(), StoreError> {
        let mut records = self.lock()?;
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
        Ok(())
    }

    fn save(&self, record: SessionRecord) -> Result<(), StoreError> {
        let mut records = self.lock()?;
        if let Some(existing) = records.get(&record.id) {
            ensure_immutable_session_fields_match(existing, &record)?;
        }
        records.insert(record.id.clone(), record);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use remuda_core::{AttachToken, AttemptId, SessionPhase};

    fn record() -> SessionRecord {
        SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-memory-store".into(),
            request_fingerprint: "memory-store-fingerprint".into(),
            phase: SessionPhase::Accepted,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: None,
            attach_token_hash: AttachToken::from_random_bytes([16; 32]).verifier(),
            bootstrap: None,
            durable_launch: None,
            causation_id: "memory-store".into(),
        }
    }

    #[test]
    fn memory_store_enforces_the_same_immutable_identity_rules_as_file_store() {
        let store = MemoryStore::default();
        let record = record();
        store.insert(record.clone()).expect("insert record");
        assert_eq!(
            store.get(&record.id).expect("lookup by session"),
            Some(record.clone())
        );
        assert_eq!(
            store
                .get_by_attempt(&record.attempt_id)
                .expect("lookup by attempt"),
            Some(record.clone())
        );
        assert_eq!(
            store
                .get_by_idempotency(&record.idempotency_key)
                .expect("lookup by idempotency"),
            Some(record.clone())
        );

        let mut duplicate_key = record.clone();
        duplicate_key.id = SessionId::new();
        duplicate_key.attempt_id = AttemptId::new();
        assert_eq!(
            store.insert(duplicate_key),
            Err(StoreError("duplicate immutable session identity".into()))
        );

        let mut mutated = record.clone();
        mutated.idempotency_key = "idem-mutated".into();
        assert_eq!(
            store.save(mutated),
            Err(StoreError("cannot mutate immutable session fields".into()))
        );
        assert_eq!(store.all().expect("read original"), vec![record]);
    }
}
