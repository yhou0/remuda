//! Host-local admission and lifecycle owner for the `remudad` daemon.

#![forbid(unsafe_code)]

use remuda_core::{
    CapabilitySet, CreatedSession, Durability, FailureClass, Isolation, OperationResult, Provider,
    ProviderError, ProviderSession, SessionId, SessionPhase, SessionRecord, SessionSpec,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Persistence boundary. A production adapter can back this with `SQLite` without changing lifecycle rules.
pub trait SessionStore: Send + Sync {
    /// Returns the daemon's durable source of truth.
    ///
    /// # Errors
    ///
    /// Returns an error when durable records cannot be read.
    fn all(&self) -> Result<Vec<SessionRecord>, StoreError>;
    /// Atomically inserts a new immutable attempt.
    ///
    /// # Errors
    ///
    /// Returns an error when the attempt exists or cannot be persisted.
    fn insert(&self, record: SessionRecord) -> Result<(), StoreError>;
    /// Atomically replaces the complete record for its immutable ID.
    ///
    /// # Errors
    ///
    /// Returns an error when the record cannot be persisted.
    fn save(&self, record: SessionRecord) -> Result<(), StoreError>;
}

/// Store errors never reveal credential material.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoreError(pub String);

/// A deterministic in-memory store for the daemon's contract tests and mock provider.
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

/// A host-local daemon. `max_sessions` is normally two for macOS hosts under the Apple VM limit.
pub struct Daemon<P, S> {
    provider: P,
    store: S,
    max_sessions: usize,
}

impl<P: Provider, S: SessionStore> Daemon<P, S> {
    /// Creates a daemon with a provider-specific capacity limit.
    #[must_use]
    pub const fn new(provider: P, store: S, max_sessions: usize) -> Self {
        Self {
            provider,
            store,
            max_sessions,
        }
    }

    /// Performs fail-closed, zero-side-effect admission and then provisions a session.
    pub fn request(
        &self,
        spec: &SessionSpec,
        causation_id: impl Into<String>,
    ) -> OperationResult<SessionRecord> {
        let causation_id = causation_id.into();
        if let Err(error) = spec.validate() {
            return OperationResult::failure(
                FailureClass::AuthorActionable,
                causation_id,
                error.to_string(),
            );
        }
        if !self
            .provider
            .capabilities()
            .satisfies(&spec.required_capabilities)
        {
            return OperationResult::failure(
                FailureClass::CapabilityUnsatisfiable,
                causation_id,
                "provider does not exactly satisfy the requested capability set",
            );
        }
        let active = match self.store.all() {
            Ok(records) => records
                .into_iter()
                .filter(|record| record.phase.consumes_capacity())
                .count(),
            Err(error) => {
                return OperationResult::failure(
                    FailureClass::TransientInfrastructure,
                    causation_id,
                    error.0,
                );
            }
        };
        if active >= self.max_sessions {
            return OperationResult::failure(
                FailureClass::CapacityBusy,
                causation_id,
                "host-local session capacity is exhausted",
            );
        }

        let mut record = SessionRecord {
            id: SessionId::new(),
            phase: SessionPhase::Provisioning,
            provider_resource_id: None,
            guest_cwd: None,
            causation_id: causation_id.clone(),
        };
        if let Err(error) = self.store.insert(record.clone()) {
            return OperationResult::failure(
                FailureClass::TransientInfrastructure,
                causation_id,
                error.0,
            );
        }
        match self.provider.create(&record.id, spec) {
            Ok(CreatedSession {
                resource_id,
                guest_cwd,
            }) => {
                record.phase = SessionPhase::Running;
                record.provider_resource_id = Some(resource_id);
                record.guest_cwd = Some(guest_cwd);
                if let Err(error) = self.store.save(record.clone()) {
                    return OperationResult::failure(
                        FailureClass::TransientInfrastructure,
                        causation_id,
                        error.0,
                    );
                }
                OperationResult::success(record, causation_id)
            }
            Err(error) => {
                record.phase = SessionPhase::Failed;
                let _ = self.store.save(record);
                OperationResult::failure(
                    classify_provider_error(&error),
                    causation_id,
                    provider_evidence(error),
                )
            }
        }
    }

    /// Returns durable records, suitable for a `ps` transport adapter.
    ///
    /// # Errors
    ///
    /// Returns an error when the session store cannot be read.
    pub fn sessions(&self) -> Result<Vec<SessionRecord>, StoreError> {
        self.store.all()
    }

    /// Gracefully stops and idempotently destroys a running session, then returns its slot.
    ///
    /// A repeated call for a destroyed session succeeds without touching the provider. If a
    /// provider operation fails, the record remains `Stopping` so a janitor can safely retry it.
    pub fn stop_and_destroy(
        &self,
        id: &SessionId,
        causation_id: impl Into<String>,
    ) -> OperationResult<SessionRecord> {
        let causation_id = causation_id.into();
        let mut record = match self.store.all().and_then(|records| {
            records
                .into_iter()
                .find(|record| &record.id == id)
                .ok_or_else(|| StoreError("session does not exist".into()))
        }) {
            Ok(record) => record,
            Err(error) => {
                return OperationResult::failure(
                    FailureClass::AuthorActionable,
                    causation_id,
                    error.0,
                );
            }
        };

        if record.phase == SessionPhase::Destroyed {
            return OperationResult::success(record, causation_id);
        }
        if !record.phase.can_transition_to(SessionPhase::Stopping) {
            return OperationResult::failure(
                FailureClass::AuthorActionable,
                causation_id,
                format!("session cannot stop from phase {:?}", record.phase),
            );
        }
        record.phase = SessionPhase::Stopping;
        if let Err(error) = self.store.save(record.clone()) {
            return OperationResult::failure(
                FailureClass::TransientInfrastructure,
                causation_id,
                error.0,
            );
        }
        if let Err(error) = self.provider.stop(id) {
            return OperationResult::failure(
                classify_provider_error(&error),
                causation_id,
                provider_evidence(error),
            );
        }
        if let Err(error) = self.provider.destroy(id) {
            return OperationResult::failure(
                classify_provider_error(&error),
                causation_id,
                provider_evidence(error),
            );
        }
        record.phase = SessionPhase::Destroyed;
        if let Err(error) = self.store.save(record.clone()) {
            return OperationResult::failure(
                FailureClass::TransientInfrastructure,
                causation_id,
                error.0,
            );
        }
        OperationResult::success(record, causation_id)
    }

    /// Reconciles provider reality after restart without inventing a second lifecycle source of truth.
    ///
    /// # Errors
    ///
    /// Returns an error when either the provider or durable store cannot be read or updated.
    pub fn reconcile(&self) -> Result<Vec<SessionId>, StoreError> {
        let provider_sessions = self
            .provider
            .list()
            .map_err(|error| StoreError(provider_evidence(error)))?;
        let provider_ids: BTreeMap<_, _> = provider_sessions
            .into_iter()
            .map(|session| (session.id, session.phase))
            .collect();
        let mut changed = Vec::new();
        for mut record in self.store.all()? {
            if record.phase.consumes_capacity() && !provider_ids.contains_key(&record.id) {
                record.phase = SessionPhase::Failed;
                self.store.save(record.clone())?;
                changed.push(record.id);
            }
        }
        Ok(changed)
    }
}

fn classify_provider_error(error: &ProviderError) -> FailureClass {
    match error {
        ProviderError::InvalidRequest(_) => FailureClass::AuthorActionable,
        ProviderError::Unavailable(_) => FailureClass::TransientInfrastructure,
        ProviderError::NotFound | ProviderError::Unsupported => {
            FailureClass::CapabilityUnsatisfiable
        }
    }
}

fn provider_evidence(error: ProviderError) -> String {
    match error {
        ProviderError::NotFound => "provider resource was not found".into(),
        ProviderError::Unsupported => "provider does not support this operation".into(),
        ProviderError::Unavailable(message) | ProviderError::InvalidRequest(message) => message,
    }
}

/// A provider for deterministic tests and local protocol exploration. It never launches a VM.
#[derive(Clone)]
pub struct MockProvider {
    state: Arc<MockState>,
}

struct MockState {
    capabilities: CapabilitySet,
    sessions: Mutex<BTreeMap<SessionId, ProviderSession>>,
    create_calls: AtomicUsize,
}

impl Default for MockProvider {
    fn default() -> Self {
        Self::new(
            CapabilitySet::new()
                .with_fact("os", "darwin")
                .with_fact("xcode", "16.4")
                .with_fact("simulator", "ios-18")
                .with_isolation(Isolation::Vm)
                .with_durability(Durability::Durable),
        )
    }
}

impl MockProvider {
    /// Creates a stateful mock with an explicit capability inventory.
    #[must_use]
    pub fn new(capabilities: CapabilitySet) -> Self {
        Self {
            state: Arc::new(MockState {
                capabilities,
                sessions: Mutex::new(BTreeMap::new()),
                create_calls: AtomicUsize::new(0),
            }),
        }
    }

    /// Returns the number of provider create calls, making zero-side-effect denial observable.
    #[must_use]
    pub fn create_calls(&self) -> usize {
        self.state.create_calls.load(Ordering::Relaxed)
    }

    /// Simulates a resource disappearing outside the daemon, such as a host crash or manual delete.
    ///
    /// # Errors
    ///
    /// Returns an availability error if the mock's shared state is poisoned.
    pub fn evict(&self, id: &SessionId) -> Result<bool, ProviderError> {
        Ok(self
            .state
            .sessions
            .lock()
            .map_err(|_| ProviderError::Unavailable("mock provider lock poisoned".into()))?
            .remove(id)
            .is_some())
    }
}

impl Provider for MockProvider {
    fn name(&self) -> &'static str {
        "mock"
    }
    fn capabilities(&self) -> CapabilitySet {
        self.state.capabilities.clone()
    }
    fn doctor(&self) -> Vec<remuda_core::DoctorCheck> {
        vec![remuda_core::DoctorCheck {
            name: "mock provider".into(),
            passed: true,
            evidence: "no external resources required".into(),
        }]
    }
    fn create(&self, id: &SessionId, _spec: &SessionSpec) -> Result<CreatedSession, ProviderError> {
        self.state.create_calls.fetch_add(1, Ordering::Relaxed);
        self.state
            .sessions
            .lock()
            .map_err(|_| ProviderError::Unavailable("mock provider lock poisoned".into()))?
            .insert(
                id.clone(),
                ProviderSession {
                    id: id.clone(),
                    phase: SessionPhase::Running,
                },
            );
        Ok(CreatedSession {
            resource_id: format!("mock-{id}"),
            guest_cwd: "/workspace".into(),
        })
    }
    fn stop(&self, id: &SessionId) -> Result<(), ProviderError> {
        if self
            .state
            .sessions
            .lock()
            .map_err(|_| ProviderError::Unavailable("mock provider lock poisoned".into()))?
            .contains_key(id)
        {
            Ok(())
        } else {
            Err(ProviderError::NotFound)
        }
    }
    fn destroy(&self, id: &SessionId) -> Result<(), ProviderError> {
        self.state
            .sessions
            .lock()
            .map_err(|_| ProviderError::Unavailable("mock provider lock poisoned".into()))?
            .remove(id);
        Ok(())
    }
    fn list(&self) -> Result<Vec<ProviderSession>, ProviderError> {
        Ok(self
            .state
            .sessions
            .lock()
            .map_err(|_| ProviderError::Unavailable("mock provider lock poisoned".into()))?
            .values()
            .cloned()
            .collect())
    }
    fn poll_events(&self) -> Result<Vec<remuda_core::ProviderEvent>, ProviderError> {
        Ok(vec![])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use remuda_core::SessionSpec;

    fn spec() -> SessionSpec {
        SessionSpec {
            image_digest: "ghcr.io/example/macos@sha256:abc123".into(),
            required_capabilities: CapabilitySet::new().with_fact("os", "darwin"),
            relocatable: false,
        }
    }

    #[test]
    fn capacity_is_checked_before_provider_side_effects() {
        let provider = MockProvider::default();
        let daemon = Daemon::new(provider.clone(), MemoryStore::default(), 1);
        assert!(daemon.request(&spec(), "first").value.is_some());
        let second = daemon.request(&spec(), "second");
        assert_eq!(second.failure, Some(FailureClass::CapacityBusy));
        assert_eq!(daemon.sessions().expect("store is healthy").len(), 1);
        assert_eq!(provider.create_calls(), 1);
    }

    #[test]
    fn invalid_digest_does_not_create_a_durable_attempt() {
        let provider = MockProvider::default();
        let daemon = Daemon::new(provider.clone(), MemoryStore::default(), 2);
        let invalid = SessionSpec {
            image_digest: "latest".into(),
            ..spec()
        };
        let result = daemon.request(&invalid, "bad-request");
        assert_eq!(result.failure, Some(FailureClass::AuthorActionable));
        assert!(daemon.sessions().expect("store is healthy").is_empty());
        assert_eq!(provider.create_calls(), 0);
    }

    #[test]
    fn provider_loss_is_reconciled_after_restart() {
        let provider = MockProvider::default();
        let store = MemoryStore::default();
        let daemon = Daemon::new(provider.clone(), store.clone(), 2);
        let record = daemon.request(&spec(), "launch").value.expect("accepted");
        assert!(provider.evict(&record.id).expect("mock is healthy"));

        let restarted = Daemon::new(provider, store, 2);
        assert_eq!(restarted.reconcile().expect("reconciled"), vec![record.id]);
        assert_eq!(
            restarted.sessions().expect("readable")[0].phase,
            SessionPhase::Failed
        );
    }

    #[test]
    fn graceful_destroy_returns_capacity_and_is_idempotent() {
        let provider = MockProvider::default();
        let daemon = Daemon::new(provider.clone(), MemoryStore::default(), 1);
        let first = daemon.request(&spec(), "first").value.expect("accepted");
        let stopped = daemon
            .stop_and_destroy(&first.id, "stop")
            .value
            .expect("stopped");
        assert_eq!(stopped.phase, SessionPhase::Destroyed);
        assert!(
            daemon
                .stop_and_destroy(&first.id, "stop-again")
                .value
                .is_some()
        );
        assert!(daemon.request(&spec(), "replacement").value.is_some());
        assert_eq!(provider.create_calls(), 2);
    }
}
