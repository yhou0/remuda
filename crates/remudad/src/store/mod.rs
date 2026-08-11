mod file;
mod memory;

pub use file::FileSessionStore;
pub use memory::MemoryStore;

use remuda_core::{AttemptId, SessionId, SessionRecord};
use std::fmt;

/// Persistence boundary for the daemon's authoritative session records.
pub trait SessionStore: Send + Sync {
    /// Returns every durable record.
    ///
    /// # Errors
    ///
    /// Returns an error when records cannot be read.
    fn all(&self) -> Result<Vec<SessionRecord>, StoreError>;
    /// Returns at most one record for an exact daemon-generated session ID.
    ///
    /// Implementations with a native key lookup should override this default. The default keeps
    /// compatibility stores correct while preserving the exact-query boundary for the daemon.
    ///
    /// # Errors
    ///
    /// Returns an error when the store cannot be read.
    fn get(&self, id: &SessionId) -> Result<Option<SessionRecord>, StoreError> {
        exact_record(
            self.all()?,
            |record| &record.id == id,
            "ambiguous exact session identity",
        )
    }
    /// Returns at most one record for an immutable caller attempt identity.
    ///
    /// # Errors
    ///
    /// Returns an error when the store cannot be read.
    fn get_by_attempt(&self, attempt_id: &AttemptId) -> Result<Option<SessionRecord>, StoreError> {
        exact_record(
            self.all()?,
            |record| &record.attempt_id == attempt_id,
            "ambiguous exact attempt identity",
        )
    }
    /// Returns at most one record for an immutable idempotency key.
    ///
    /// # Errors
    ///
    /// Returns an error when the store cannot be read.
    fn get_by_idempotency(&self, key: &str) -> Result<Option<SessionRecord>, StoreError> {
        exact_record(
            self.all()?,
            |record| record.idempotency_key == key,
            "ambiguous exact idempotency identity",
        )
    }
    /// Atomically inserts a new immutable session attempt.
    ///
    /// # Errors
    ///
    /// Returns an error when persistence fails or the ID exists.
    fn insert(&self, record: SessionRecord) -> Result<(), StoreError>;
    /// Atomically replaces a complete record by its immutable ID.
    ///
    /// # Errors
    ///
    /// Returns an error when persistence fails.
    fn save(&self, record: SessionRecord) -> Result<(), StoreError>;
}

fn exact_record(
    records: Vec<SessionRecord>,
    matches: impl Fn(&SessionRecord) -> bool,
    ambiguity: &'static str,
) -> Result<Option<SessionRecord>, StoreError> {
    let mut matches = records.into_iter().filter(matches);
    let record = matches.next();
    if matches.next().is_some() {
        return Err(StoreError(ambiguity.into()));
    }
    Ok(record)
}

/// Persistence failure that never includes credentials or payload data.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoreError(pub String);

pub(crate) fn ensure_immutable_session_fields_match(
    existing: &SessionRecord,
    replacement: &SessionRecord,
) -> Result<(), StoreError> {
    if existing.attempt_id != replacement.attempt_id
        || existing.idempotency_key != replacement.idempotency_key
        || existing.request_fingerprint != replacement.request_fingerprint
        || existing.workspace_root != replacement.workspace_root
        || !durable_launch_immutable_fields_match(
            existing.durable_launch.as_ref(),
            replacement.durable_launch.as_ref(),
        )
    {
        return Err(StoreError("cannot mutate immutable session fields".into()));
    }
    Ok(())
}

fn durable_launch_immutable_fields_match(
    existing: Option<&remuda_core::DurableLaunch>,
    replacement: Option<&remuda_core::DurableLaunch>,
) -> bool {
    match (existing, replacement) {
        (None, None) => true,
        (Some(existing), Some(replacement)) => {
            existing.workload == replacement.workload
                && existing.descriptor_version == replacement.descriptor_version
                && existing.relay_protocol_version == replacement.relay_protocol_version
                && existing.relay_identity == replacement.relay_identity
                && existing.guest_workspace == replacement.guest_workspace
        }
        (None, Some(_)) | (Some(_), None) => false,
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl std::error::Error for StoreError {}

#[cfg(test)]
mod tests {
    use super::*;
    use remuda_core::{AttachToken, SessionPhase};

    struct DuplicateCompatibilityStore(SessionRecord);

    impl SessionStore for DuplicateCompatibilityStore {
        fn all(&self) -> Result<Vec<SessionRecord>, StoreError> {
            Ok(vec![self.0.clone(), self.0.clone()])
        }

        fn insert(&self, _record: SessionRecord) -> Result<(), StoreError> {
            unreachable!("lookup-only test store")
        }

        fn save(&self, _record: SessionRecord) -> Result<(), StoreError> {
            unreachable!("lookup-only test store")
        }
    }

    fn record() -> SessionRecord {
        SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-duplicate-compatibility".into(),
            request_fingerprint: "duplicate-compatibility".into(),
            phase: SessionPhase::Accepted,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: None,
            attach_token_hash: AttachToken::from_random_bytes([26; 32]).verifier(),
            bootstrap: None,
            durable_launch: None,
            causation_id: "duplicate-compatibility".into(),
        }
    }

    #[test]
    fn default_exact_lookups_fail_closed_when_a_compatibility_store_is_ambiguous() {
        let record = record();
        let store = DuplicateCompatibilityStore(record.clone());

        assert_eq!(
            store.get(&record.id),
            Err(StoreError("ambiguous exact session identity".into()))
        );
        assert_eq!(
            store.get_by_attempt(&record.attempt_id),
            Err(StoreError("ambiguous exact attempt identity".into()))
        );
        assert_eq!(
            store.get_by_idempotency(&record.idempotency_key),
            Err(StoreError("ambiguous exact idempotency identity".into()))
        );
    }
}
