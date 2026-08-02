use super::*;
use remuda_core::{
    AttemptId, CapabilitySet, FailureClass, Provider, SessionId, SessionPhase, SessionRecord,
    SessionSpec, WorkspaceRoot,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::{env, fs};

fn spec() -> SessionSpec {
    let attempt_id = AttemptId::new();
    SessionSpec {
        idempotency_key: format!("idem.{}", attempt_id.as_str()),
        attempt_id,
        image_digest: "ghcr.io/example/macos@sha256:abc123".into(),
        required_capabilities: CapabilitySet::new().with_fact("os", "darwin"),
        workspace_root: None,
        relocatable: false,
    }
}

#[test]
fn capacity_denial_never_calls_the_provider() {
    let provider = MockProvider::default();
    let daemon = Daemon::new(provider.clone(), MemoryStore::default(), 1);
    assert!(daemon.request(&spec(), "first").value.is_some());
    assert_eq!(
        daemon.request(&spec(), "second").failure,
        Some(FailureClass::CapacityBusy)
    );
    assert_eq!(provider.create_calls(), 1);
}

#[test]
fn inaccessible_workspace_root_is_rejected_before_capacity_or_provider_effects() {
    let provider = MockProvider::default();
    let daemon = Daemon::new(provider.clone(), MemoryStore::default(), 1);
    let mut request = spec();
    request.workspace_root = Some(
        WorkspaceRoot::parse("/private/remuda-nonexistent-workspace-root")
            .expect("absolute root syntax"),
    );

    let result = daemon.request(&request, "workspace-root-validation");

    assert_eq!(result.failure, Some(FailureClass::AuthorActionable));
    assert_eq!(provider.create_calls(), 0);
    assert!(daemon.sessions().expect("read store").is_empty());
}

#[test]
fn an_idempotent_workspace_replay_returns_its_record_after_the_root_disappears() {
    let root = env::temp_dir().join(format!("remuda-replay-root-{}", SessionId::new()));
    fs::create_dir(&root).expect("create temporary workspace root");
    let provider = MockProvider::default();
    let daemon = Daemon::new(provider.clone(), MemoryStore::default(), 1);
    let mut request = spec();
    request.workspace_root = Some(
        WorkspaceRoot::parse(root.to_string_lossy().into_owned()).expect("absolute root syntax"),
    );

    let original = daemon
        .request(&request, "workspace-original")
        .value
        .expect("first workspace request");
    fs::remove_dir(&root).expect("remove root after durable admission");
    let replay = daemon
        .request(&request, "workspace-replay")
        .value
        .expect("idempotent replay returns durable record");

    assert_eq!(replay.id, original.id);
    assert_eq!(provider.create_calls(), 1);
}

#[test]
fn concurrent_distinct_starts_reserve_capacity_before_provider_creation() {
    let provider = MockProvider::default();
    let daemon = Arc::new(Daemon::new(provider.clone(), MemoryStore::default(), 1));
    let barrier = Arc::new(Barrier::new(2));
    let first_daemon = Arc::clone(&daemon);
    let first_barrier = Arc::clone(&barrier);
    let first = std::thread::spawn(move || {
        first_barrier.wait();
        first_daemon.request(&spec(), "concurrent-first")
    });
    let second_daemon = Arc::clone(&daemon);
    let second_barrier = Arc::clone(&barrier);
    let second = std::thread::spawn(move || {
        second_barrier.wait();
        second_daemon.request(&spec(), "concurrent-second")
    });

    let results = [
        first.join().expect("first start"),
        second.join().expect("second start"),
    ];

    assert_eq!(
        results
            .iter()
            .filter(|result| result.value.is_some())
            .count(),
        1
    );
    assert_eq!(
        results
            .iter()
            .filter(|result| result.failure == Some(FailureClass::CapacityBusy))
            .count(),
        1
    );
    assert_eq!(provider.create_calls(), 1);
}

#[test]
fn provider_loss_is_marked_failed_after_reconciliation() {
    let provider = MockProvider::default();
    let store = MemoryStore::default();
    let daemon = Daemon::new(provider.clone(), store.clone(), 2);
    let record = daemon.request(&spec(), "launch").value.expect("accepted");
    assert!(provider.evict(&record.id).expect("healthy mock"));

    let restarted = Daemon::new(provider, store, 2);
    assert_eq!(restarted.reconcile().expect("reconciled"), vec![record.id]);
    assert_eq!(
        restarted.sessions().expect("readable")[0].phase,
        SessionPhase::Failed
    );
}

#[test]
fn cleanup_is_idempotent_and_returns_capacity() {
    let provider = MockProvider::default();
    let daemon = Daemon::new(provider.clone(), MemoryStore::default(), 1);
    let record = daemon.request(&spec(), "first").value.expect("accepted");
    assert_eq!(
        daemon
            .stop_and_destroy(&record.id, "stop")
            .value
            .expect("stopped")
            .phase,
        SessionPhase::Destroyed
    );
    assert!(daemon.stop_and_destroy(&record.id, "retry").value.is_some());
    assert!(daemon.request(&spec(), "replacement").value.is_some());
    assert_eq!(provider.create_calls(), 2);
}

#[test]
fn stopping_a_failed_terminal_record_is_idempotent_without_provider_cleanup() {
    let provider = MockProvider::default();
    let store = MemoryStore::default();
    let id = SessionId::new();
    store
        .insert(SessionRecord {
            id: id.clone(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-terminal-failed".into(),
            request_fingerprint: "terminal-failed".into(),
            phase: SessionPhase::Failed,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: None,
            causation_id: "failed-terminal".into(),
        })
        .expect("seed failed record");
    let daemon = Daemon::new(provider.clone(), store, 1);

    let result = daemon.stop_and_destroy(&id, "stop-terminal-failed");

    assert_eq!(
        result.value.expect("terminal result").phase,
        SessionPhase::Failed
    );
    assert_eq!(provider.create_calls(), 0);
}

#[derive(Clone, Default)]
struct FailBootingSaveStore {
    inner: MemoryStore,
}

impl SessionStore for FailBootingSaveStore {
    fn all(&self) -> Result<Vec<remuda_core::SessionRecord>, StoreError> {
        self.inner.all()
    }

    fn insert(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        self.inner.insert(record)
    }

    fn save(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        if record.phase == SessionPhase::Booting {
            return Err(StoreError(
                "injected failure while persisting Booting".into(),
            ));
        }
        self.inner.save(record)
    }
}

#[test]
fn booting_persistence_failure_compensates_the_created_provider_resource() {
    let provider = MockProvider::default();
    let store = FailBootingSaveStore::default();
    let daemon = Daemon::new(provider.clone(), store.clone(), 1);

    let result = daemon.request(&spec(), "save-failure");

    assert_eq!(result.failure, Some(FailureClass::TransientInfrastructure));
    assert!(
        provider.list().expect("list mock resources").is_empty(),
        "a resource created before a failed durable save must be compensated"
    );
    assert_eq!(
        store.all().expect("read durable compensation result")[0].phase,
        SessionPhase::Destroyed
    );
}

#[derive(Clone)]
struct CreateThenFailProvider {
    inner: MockProvider,
}

impl Provider for CreateThenFailProvider {
    fn name(&self) -> &'static str {
        "create-then-fail"
    }

    fn capabilities(&self) -> CapabilitySet {
        self.inner.capabilities()
    }

    fn doctor(&self) -> Vec<remuda_core::DoctorCheck> {
        self.inner.doctor()
    }

    fn create(
        &self,
        id: &SessionId,
        requested: &SessionSpec,
    ) -> Result<remuda_core::CreatedSession, remuda_core::ProviderError> {
        let _ = self.inner.create(id, requested)?;
        Err(remuda_core::ProviderError::Unavailable(
            "injected post-create failure".into(),
        ))
    }

    fn stop(&self, id: &SessionId) -> Result<(), remuda_core::ProviderError> {
        self.inner.stop(id)
    }

    fn destroy(&self, id: &SessionId) -> Result<(), remuda_core::ProviderError> {
        self.inner.destroy(id)
    }

    fn list(&self) -> Result<Vec<remuda_core::ProviderSession>, remuda_core::ProviderError> {
        self.inner.list()
    }

    fn poll_events(&self) -> Result<Vec<remuda_core::ProviderEvent>, remuda_core::ProviderError> {
        self.inner.poll_events()
    }
}

#[test]
fn provider_create_error_after_resource_creation_is_compensated() {
    let mock = MockProvider::default();
    let provider = CreateThenFailProvider {
        inner: mock.clone(),
    };
    let store = MemoryStore::default();
    let daemon = Daemon::new(provider, store.clone(), 1);

    let result = daemon.request(&spec(), "post-create-failure");

    assert_eq!(result.failure, Some(FailureClass::TransientInfrastructure));
    assert!(mock.list().expect("list cleaned mock resource").is_empty());
    assert_eq!(
        store.all().expect("read durable compensation result")[0].phase,
        SessionPhase::Destroyed
    );
}

#[derive(Clone)]
struct FailOnceDestroyedSaveStore {
    inner: MemoryStore,
    fail_destroyed_save: Arc<AtomicBool>,
}

impl Default for FailOnceDestroyedSaveStore {
    fn default() -> Self {
        Self {
            inner: MemoryStore::default(),
            fail_destroyed_save: Arc::new(AtomicBool::new(true)),
        }
    }
}

impl SessionStore for FailOnceDestroyedSaveStore {
    fn all(&self) -> Result<Vec<remuda_core::SessionRecord>, StoreError> {
        self.inner.all()
    }

    fn insert(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        self.inner.insert(record)
    }

    fn save(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        if record.phase == SessionPhase::Destroyed
            && self.fail_destroyed_save.swap(false, Ordering::SeqCst)
        {
            return Err(StoreError(
                "injected failure while persisting Destroyed".into(),
            ));
        }
        self.inner.save(record)
    }
}

#[test]
fn a_repeated_stop_resumes_a_persisted_cleanup_plan() {
    let provider = MockProvider::default();
    let store = FailOnceDestroyedSaveStore::default();
    let daemon = Daemon::new(provider, store.clone(), 1);
    let record = daemon.request(&spec(), "launch").value.expect("accepted");

    let first_stop = daemon.stop_and_destroy(&record.id, "stop");

    assert_eq!(
        first_stop.failure,
        Some(FailureClass::TransientInfrastructure)
    );
    assert_eq!(
        store.all().expect("read retryable cleanup state")[0].phase,
        SessionPhase::Stopping
    );
    assert_eq!(
        daemon
            .stop_and_destroy(&record.id, "retry")
            .value
            .expect("repeated stop resumes cleanup")
            .phase,
        SessionPhase::Destroyed
    );
}

#[test]
fn reconciliation_compensates_a_provider_resource_left_in_provisioning() {
    let provider = MockProvider::default();
    let store = MemoryStore::default();
    let session_id = SessionId::new();
    let requested = spec();
    provider
        .create(&session_id, &requested)
        .expect("seed created mock resource");
    store
        .insert(SessionRecord {
            id: session_id.clone(),
            attempt_id: requested.attempt_id.clone(),
            idempotency_key: requested.idempotency_key.clone(),
            request_fingerprint: requested.fingerprint(),
            phase: SessionPhase::Provisioning,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: None,
            causation_id: "interrupted-create".into(),
        })
        .expect("seed durable provisioning record");
    let daemon = Daemon::new(provider.clone(), store.clone(), 1);

    assert_eq!(daemon.reconcile().expect("reconcile"), vec![session_id]);
    assert!(provider.list().expect("list cleaned provider").is_empty());
    assert_eq!(
        store.all().expect("read reconciled record")[0].phase,
        SessionPhase::Destroyed
    );
}
