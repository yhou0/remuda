use super::*;
use remuda_core::{
    AbsoluteGuestPath, AttachToken, AttachTokenHash, AttemptId, BootstrapDelivery,
    BootstrapDeliveryStatus, BootstrapMetadata, BootstrapSecret, CapabilitySet, CreatedSession,
    DoctorCheck, FailureClass, GuestRelayPhase, Provider, ProviderAttachment, ProviderError,
    ProviderEvent, ProviderSession, RelayInspection, SessionId, SessionPhase, SessionRecord,
    SessionSpec, WorkloadSpec, WorkspaceRoot,
};
use std::collections::BTreeMap;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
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
        workload: None,
        bootstrap: None,
    }
}

fn attach_token_hash() -> AttachTokenHash {
    AttachToken::from_random_bytes([17; 32]).verifier()
}

fn bootstrap_spec() -> SessionSpec {
    let mut requested = spec();
    let expiry = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock after epoch")
        .as_millis()
        .saturating_add(60_000)
        .try_into()
        .expect("test expiry fits in u64");
    requested.bootstrap = Some(
        BootstrapSecret::new(
            "bootstrap-test",
            expiry,
            AbsoluteGuestPath::parse("/private/remuda/bootstrap").expect("safe private path"),
            b"seeded-bootstrap-marker".to_vec(),
        )
        .expect("valid bootstrap"),
    );
    requested
}

fn declared_workload_spec() -> SessionSpec {
    let mut requested = spec();
    requested.workload = Some(
        WorkloadSpec::new(vec![
            "/usr/local/bin/remuda-fixture".into(),
            "--label=exact argument boundary".into(),
        ])
        .expect("valid declared workload"),
    );
    requested
}

#[test]
fn declared_workload_is_persisted_before_provider_creation_with_exact_launch_facts() {
    let provider = MockProvider::default();
    let store = MemoryStore::default();
    let daemon = Daemon::new(provider.clone(), store.clone(), 1);
    let requested = declared_workload_spec();

    let record = daemon
        .request(&requested, "declared-workload-admission")
        .value
        .expect("accept declared workload");
    let durable_launch = record
        .durable_launch
        .as_ref()
        .expect("durable launch facts");

    assert_eq!(
        durable_launch.workload,
        remuda_core::DurableWorkload::DeclaredV1(
            requested.workload.clone().expect("declared workload")
        )
    );
    assert_eq!(durable_launch.guest_workspace.as_str(), "/workspace");
    assert_eq!(
        durable_launch.status,
        remuda_core::DurableLaunchStatus::Starting
    );
    assert_eq!(
        durable_launch.descriptor_version,
        remuda_core::LAUNCH_DESCRIPTOR_VERSION_V1
    );
    assert_eq!(
        durable_launch.relay_protocol_version,
        remuda_core::RELAY_PROTOCOL_VERSION_V1
    );
    assert_eq!(
        durable_launch.relay_identity,
        format!("relay-{}", record.id)
    );
    assert_eq!(provider.create_calls(), 1);
    assert_eq!(store.all().expect("durable record"), vec![record]);
}

#[derive(Clone)]
struct RelayReadyProvider(MockProvider);

impl Provider for RelayReadyProvider {
    fn name(&self) -> &'static str {
        "relay-ready"
    }

    fn capabilities(&self) -> CapabilitySet {
        self.0.capabilities()
    }

    fn doctor(&self) -> Vec<DoctorCheck> {
        self.0.doctor()
    }

    fn declared_guest_workspace(
        &self,
        spec: &SessionSpec,
    ) -> Result<AbsoluteGuestPath, ProviderError> {
        self.0.declared_guest_workspace(spec)
    }

    fn create(
        &self,
        id: &SessionId,
        spec: &SessionSpec,
        attach_token_hash: &AttachTokenHash,
    ) -> Result<CreatedSession, ProviderError> {
        let mut created = self.0.create(id, spec, attach_token_hash)?;
        created.relay_ready = true;
        Ok(created)
    }

    fn stop(&self, id: &SessionId) -> Result<(), ProviderError> {
        self.0.stop(id)
    }

    fn destroy(&self, id: &SessionId) -> Result<(), ProviderError> {
        self.0.destroy(id)
    }

    fn list(&self) -> Result<Vec<ProviderSession>, ProviderError> {
        self.0.list()
    }

    fn poll_events(&self) -> Result<Vec<ProviderEvent>, ProviderError> {
        self.0.poll_events()
    }
}

#[test]
fn relay_acknowledgement_advances_the_durable_launch_status_to_ready() {
    let provider = RelayReadyProvider(MockProvider::default());
    let store = MemoryStore::default();
    let daemon = Daemon::new(provider, store.clone(), 1);

    let record = daemon
        .request(&declared_workload_spec(), "relay-ready-admission")
        .value
        .expect("accept declared workload after relay acknowledgement");

    assert_eq!(
        record
            .durable_launch
            .as_ref()
            .expect("durable launch")
            .status,
        remuda_core::DurableLaunchStatus::Ready
    );
    assert_eq!(store.all().expect("durable record"), vec![record]);
}

#[derive(Clone)]
struct RelayInspectionProvider {
    inner: MockProvider,
    relay_ready_on_create: bool,
    inspections: Arc<Mutex<BTreeMap<SessionId, RelayInspection>>>,
}

impl RelayInspectionProvider {
    fn new(relay_ready_on_create: bool) -> Self {
        Self {
            inner: MockProvider::default(),
            relay_ready_on_create,
            inspections: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    fn replace_inspection(&self, inspection: RelayInspection) {
        self.inspections
            .lock()
            .expect("relay inspection test state")
            .insert(inspection.session_id.clone(), inspection);
    }
}

impl Provider for RelayInspectionProvider {
    fn name(&self) -> &'static str {
        "relay-inspection"
    }

    fn capabilities(&self) -> CapabilitySet {
        self.inner.capabilities()
    }

    fn doctor(&self) -> Vec<DoctorCheck> {
        self.inner.doctor()
    }

    fn declared_guest_workspace(
        &self,
        spec: &SessionSpec,
    ) -> Result<AbsoluteGuestPath, ProviderError> {
        self.inner.declared_guest_workspace(spec)
    }

    fn create(
        &self,
        id: &SessionId,
        spec: &SessionSpec,
        attach_token_hash: &AttachTokenHash,
    ) -> Result<CreatedSession, ProviderError> {
        let mut created = self.inner.create(id, spec, attach_token_hash)?;
        created.relay_ready = self.relay_ready_on_create;
        self.inspections
            .lock()
            .map_err(|_| {
                ProviderError::Unavailable("relay inspection test state is unavailable".into())
            })?
            .insert(
                id.clone(),
                RelayInspection {
                    session_id: id.clone(),
                    attempt_id: spec.attempt_id.clone(),
                    relay_identity: format!("relay-{id}"),
                    phase: GuestRelayPhase::Ready,
                },
            );
        Ok(created)
    }

    fn stop(&self, id: &SessionId) -> Result<(), ProviderError> {
        self.inner.stop(id)
    }

    fn destroy(&self, id: &SessionId) -> Result<(), ProviderError> {
        self.inner.destroy(id)
    }

    fn list(&self) -> Result<Vec<ProviderSession>, ProviderError> {
        self.inner.list()
    }

    fn poll_events(&self) -> Result<Vec<ProviderEvent>, ProviderError> {
        self.inner.poll_events()
    }

    fn inspect_relay(&self, id: &SessionId) -> Result<RelayInspection, ProviderError> {
        self.inspections
            .lock()
            .map_err(|_| {
                ProviderError::Unavailable("relay inspection test state is unavailable".into())
            })?
            .get(id)
            .cloned()
            .ok_or(ProviderError::NotFound)
    }
}

#[test]
fn restart_promotes_a_matching_declared_relay_without_relaunching_the_workload() {
    let provider = RelayInspectionProvider::new(false);
    let store = MemoryStore::default();
    let first = Daemon::new(provider.clone(), store.clone(), 1);
    let record = first
        .request(&declared_workload_spec(), "relay-inspect-start")
        .value
        .expect("declared workload admitted");
    assert_eq!(
        record
            .durable_launch
            .as_ref()
            .expect("durable launch")
            .status,
        remuda_core::DurableLaunchStatus::Starting
    );

    let restarted = Daemon::new(provider.clone(), store.clone(), 1);
    assert_eq!(
        restarted.reconcile().expect("inspect matching relay"),
        vec![record.id.clone()]
    );
    assert_eq!(provider.inner.create_calls(), 1);
    assert_eq!(provider.inner.list().expect("provider retained").len(), 1);
    let retained = store.all().expect("read retained record");
    assert_eq!(retained[0].phase, SessionPhase::Booting);
    assert_eq!(
        retained[0]
            .durable_launch
            .as_ref()
            .expect("durable launch")
            .status,
        remuda_core::DurableLaunchStatus::Ready
    );
}

#[test]
fn restart_compensates_a_declared_workload_when_relay_identity_is_not_exact() {
    let provider = RelayInspectionProvider::new(true);
    let store = MemoryStore::default();
    let first = Daemon::new(provider.clone(), store.clone(), 1);
    let record = first
        .request(&declared_workload_spec(), "relay-inspect-mismatch-start")
        .value
        .expect("declared workload admitted");
    provider.replace_inspection(RelayInspection {
        session_id: record.id.clone(),
        attempt_id: AttemptId::parse("att-relay-inspection-other").expect("valid wrong attempt"),
        relay_identity: record
            .durable_launch
            .as_ref()
            .expect("durable launch")
            .relay_identity
            .clone(),
        phase: GuestRelayPhase::Ready,
    });

    let restarted = Daemon::new(provider.clone(), store.clone(), 1);
    assert_eq!(
        restarted.reconcile().expect("compensate mismatched relay"),
        vec![record.id.clone()]
    );
    assert!(provider.inner.list().expect("provider cleaned").is_empty());
    assert_eq!(
        store.all().expect("read compensated record")[0].phase,
        SessionPhase::Destroyed
    );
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
fn reused_attempt_with_a_different_idempotency_key_is_rejected_before_provider_effects() {
    let provider = MockProvider::default();
    let daemon = Daemon::new(provider.clone(), MemoryStore::default(), 1);
    let requested = spec();
    let original = daemon
        .request(&requested, "attempt-original")
        .value
        .expect("first attempt accepted");
    let mut conflicting = requested;
    conflicting.idempotency_key = "idem-same-attempt-different-key".into();

    let result = daemon.request(&conflicting, "attempt-conflict");

    assert_eq!(result.failure, Some(FailureClass::AuthorActionable));
    assert!(result.evidence.contains("attempt ID is already bound"));
    assert_eq!(provider.create_calls(), 1);
    assert_eq!(daemon.sessions().expect("durable sessions"), vec![original]);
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

#[derive(Clone)]
struct WrongAckProvider(MockProvider);

impl Provider for WrongAckProvider {
    fn name(&self) -> &'static str {
        "wrong-ack"
    }

    fn capabilities(&self) -> CapabilitySet {
        self.0.capabilities()
    }

    fn doctor(&self) -> Vec<DoctorCheck> {
        self.0.doctor()
    }

    fn create(
        &self,
        id: &SessionId,
        spec: &SessionSpec,
        attach_token_hash: &AttachTokenHash,
    ) -> Result<CreatedSession, ProviderError> {
        self.0.create(id, spec, attach_token_hash)
    }

    fn stop(&self, id: &SessionId) -> Result<(), ProviderError> {
        self.0.stop(id)
    }

    fn destroy(&self, id: &SessionId) -> Result<(), ProviderError> {
        self.0.destroy(id)
    }

    fn list(&self) -> Result<Vec<ProviderSession>, ProviderError> {
        self.0.list()
    }

    fn poll_events(&self) -> Result<Vec<ProviderEvent>, ProviderError> {
        self.0.poll_events()
    }

    fn attach(
        &self,
        _id: &SessionId,
        _attempt_id: &AttemptId,
        _launch: Option<&remuda_core::DurableLaunch>,
        _attach_token: &AttachToken,
    ) -> Result<ProviderAttachment, ProviderError> {
        let (stream, peer) = UnixStream::pair()
            .map_err(|error| ProviderError::Unavailable(format!("test stream: {error}")))?;
        drop(peer);
        Ok(ProviderAttachment {
            attempt_id: AttemptId::parse("att-wrong-producer").expect("valid wrong test attempt"),
            stream,
        })
    }
}

#[test]
fn wrong_producer_attempt_acknowledgement_forces_terminal_cleanup() {
    let provider = WrongAckProvider(MockProvider::default());
    let daemon = Daemon::new(provider.clone(), MemoryStore::default(), 1);
    let record = daemon
        .request(&spec(), "wrong-ack-start")
        .value
        .expect("started");
    let token = daemon
        .take_issued_attach_token(&record.id)
        .expect("initial attachment credential");

    let result = daemon.attach(&record.id, &record.attempt_id, &token, "wrong-ack-attach");

    assert_eq!(result.failure, Some(FailureClass::TransientInfrastructure));
    assert_eq!(
        daemon.sessions().expect("durable sessions")[0].phase,
        SessionPhase::Destroyed
    );
    assert!(provider.0.list().expect("provider cleanup").is_empty());
}

#[derive(Clone)]
struct BootstrapFailureProvider(MockProvider);

impl Provider for BootstrapFailureProvider {
    fn name(&self) -> &'static str {
        "bootstrap-failure"
    }

    fn capabilities(&self) -> CapabilitySet {
        self.0.capabilities()
    }

    fn doctor(&self) -> Vec<DoctorCheck> {
        self.0.doctor()
    }

    fn create(
        &self,
        id: &SessionId,
        spec: &SessionSpec,
        attach_token_hash: &AttachTokenHash,
    ) -> Result<CreatedSession, ProviderError> {
        self.0.create(id, spec, attach_token_hash)
    }

    fn stop(&self, id: &SessionId) -> Result<(), ProviderError> {
        self.0.stop(id)
    }

    fn destroy(&self, id: &SessionId) -> Result<(), ProviderError> {
        self.0.destroy(id)
    }

    fn list(&self) -> Result<Vec<ProviderSession>, ProviderError> {
        self.0.list()
    }

    fn poll_events(&self) -> Result<Vec<ProviderEvent>, ProviderError> {
        self.0.poll_events()
    }

    fn attach(
        &self,
        id: &SessionId,
        attempt_id: &AttemptId,
        launch: Option<&remuda_core::DurableLaunch>,
        attach_token: &AttachToken,
    ) -> Result<ProviderAttachment, ProviderError> {
        self.0.attach(id, attempt_id, launch, attach_token)
    }

    fn deliver_bootstrap(
        &self,
        _id: &SessionId,
        _secret: &BootstrapSecret,
    ) -> Result<BootstrapDelivery, ProviderError> {
        Err(ProviderError::Unavailable(
            "injected bootstrap delivery failure".into(),
        ))
    }

    fn remove_bootstrap(
        &self,
        id: &SessionId,
        metadata: &BootstrapMetadata,
    ) -> Result<(), ProviderError> {
        self.0.remove_bootstrap(id, metadata)
    }
}

#[test]
fn bootstrap_delivery_failure_converges_without_retaining_payload_or_capacity() {
    let provider = BootstrapFailureProvider(MockProvider::default());
    let daemon = Daemon::new(provider.clone(), MemoryStore::default(), 1);
    let requested = bootstrap_spec();
    let record = daemon
        .request(&requested, "bootstrap-failure-start")
        .value
        .expect("start accepted before delivery");
    let token = daemon
        .take_issued_attach_token(&record.id)
        .expect("initial attachment token");

    let result = daemon.attach(
        &record.id,
        &record.attempt_id,
        &token,
        "bootstrap-failure-attach",
    );

    assert_eq!(result.failure, Some(FailureClass::TransientInfrastructure));
    assert_eq!(
        daemon.sessions().expect("durable session")[0].phase,
        SessionPhase::Destroyed
    );
    assert!(provider.0.list().expect("provider cleanup").is_empty());
    assert!(
        provider
            .0
            .bootstrap_delivery(&record.id)
            .expect("redacted provider state")
            .is_none(),
        "the Mock must retain no payload or delivery state after failed delivery"
    );
}

#[derive(Clone)]
struct WrongBootstrapAcknowledgementProvider(MockProvider);

impl Provider for WrongBootstrapAcknowledgementProvider {
    fn name(&self) -> &'static str {
        "wrong-bootstrap-ack"
    }

    fn capabilities(&self) -> CapabilitySet {
        self.0.capabilities()
    }

    fn doctor(&self) -> Vec<DoctorCheck> {
        self.0.doctor()
    }

    fn create(
        &self,
        id: &SessionId,
        spec: &SessionSpec,
        attach_token_hash: &AttachTokenHash,
    ) -> Result<CreatedSession, ProviderError> {
        self.0.create(id, spec, attach_token_hash)
    }

    fn stop(&self, id: &SessionId) -> Result<(), ProviderError> {
        self.0.stop(id)
    }

    fn destroy(&self, id: &SessionId) -> Result<(), ProviderError> {
        self.0.destroy(id)
    }

    fn list(&self) -> Result<Vec<ProviderSession>, ProviderError> {
        self.0.list()
    }

    fn poll_events(&self) -> Result<Vec<ProviderEvent>, ProviderError> {
        self.0.poll_events()
    }

    fn attach(
        &self,
        id: &SessionId,
        attempt_id: &AttemptId,
        launch: Option<&remuda_core::DurableLaunch>,
        attach_token: &AttachToken,
    ) -> Result<ProviderAttachment, ProviderError> {
        self.0.attach(id, attempt_id, launch, attach_token)
    }

    fn deliver_bootstrap(
        &self,
        id: &SessionId,
        secret: &BootstrapSecret,
    ) -> Result<BootstrapDelivery, ProviderError> {
        let acknowledged = self.0.deliver_bootstrap(id, secret)?;
        Ok(BootstrapDelivery {
            id: acknowledged.id,
            guest_path: AbsoluteGuestPath::parse("/private/remuda/wrong-target")
                .expect("safe wrong target"),
        })
    }

    fn remove_bootstrap(
        &self,
        id: &SessionId,
        metadata: &BootstrapMetadata,
    ) -> Result<(), ProviderError> {
        self.0.remove_bootstrap(id, metadata)
    }
}

#[test]
fn wrong_bootstrap_acknowledgement_removes_a_possibly_written_payload_before_destruction() {
    let provider = WrongBootstrapAcknowledgementProvider(MockProvider::default());
    let daemon = Daemon::new(provider.clone(), MemoryStore::default(), 1);
    let requested = bootstrap_spec();
    let record = daemon
        .request(&requested, "wrong-bootstrap-ack-start")
        .value
        .expect("start accepted before delivery");
    let token = daemon
        .take_issued_attach_token(&record.id)
        .expect("initial attachment token");

    let result = daemon.attach(
        &record.id,
        &record.attempt_id,
        &token,
        "wrong-bootstrap-ack-attach",
    );

    assert_eq!(result.failure, Some(FailureClass::TransientInfrastructure));
    assert!(result.evidence.contains("acknowledgement did not match"));
    assert_eq!(
        daemon.sessions().expect("durable session")[0].phase,
        SessionPhase::Destroyed
    );
    assert!(provider.0.list().expect("provider cleanup").is_empty());
    assert!(
        provider
            .0
            .bootstrap_delivery(&record.id)
            .expect("redacted provider state")
            .is_none(),
        "a mismatched acknowledgement must still trigger best-effort payload removal"
    );
}

#[test]
fn restart_without_an_in_memory_bootstrap_payload_fails_closed_and_cleans_up() {
    let provider = MockProvider::default();
    let store = MemoryStore::default();
    let first = Daemon::new(provider.clone(), store.clone(), 1);
    let requested = bootstrap_spec();
    let record = first
        .request(&requested, "bootstrap-restart-start")
        .value
        .expect("start accepted");
    let token = first
        .take_issued_attach_token(&record.id)
        .expect("initial attachment token");
    let restarted = Daemon::new(provider.clone(), store.clone(), 1);

    let result = restarted.attach(
        &record.id,
        &record.attempt_id,
        &token,
        "bootstrap-restart-attach",
    );

    assert_eq!(result.failure, Some(FailureClass::TransientInfrastructure));
    assert!(result.evidence.contains("unavailable after daemon restart"));
    assert_eq!(
        store.all().expect("durable session")[0].phase,
        SessionPhase::Destroyed
    );
    assert!(provider.list().expect("provider cleanup").is_empty());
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
            attach_token_hash: AttachToken::from_random_bytes([10; 32]).verifier(),
            bootstrap: None,
            durable_launch: None,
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
struct CommitThenFailProvisioningStore {
    inner: MemoryStore,
    fail_provisioning_once: Arc<AtomicBool>,
}

impl Default for CommitThenFailProvisioningStore {
    fn default() -> Self {
        Self {
            inner: MemoryStore::default(),
            fail_provisioning_once: Arc::new(AtomicBool::new(true)),
        }
    }
}

impl SessionStore for CommitThenFailProvisioningStore {
    fn all(&self) -> Result<Vec<remuda_core::SessionRecord>, StoreError> {
        self.inner.all()
    }

    fn insert(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        self.inner.insert(record)
    }

    fn save(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        if record.phase == SessionPhase::Provisioning
            && self.fail_provisioning_once.swap(false, Ordering::SeqCst)
        {
            self.inner.save(record)?;
            return Err(StoreError(
                "injected post-commit failure while persisting Provisioning".into(),
            ));
        }
        self.inner.save(record)
    }
}

#[test]
fn restart_reconciles_a_post_commit_provisioning_error_without_creating_a_provider_resource() {
    let provider = MockProvider::default();
    let store = CommitThenFailProvisioningStore::default();
    let first = Daemon::new(provider.clone(), store.clone(), 1);

    let result = first.request(&spec(), "post-commit-provisioning");

    assert_eq!(result.failure, Some(FailureClass::TransientInfrastructure));
    assert_eq!(provider.create_calls(), 0);
    let provisioned = store
        .all()
        .expect("read uncertain durable write")
        .into_iter()
        .next()
        .expect("provisioning write committed before error");
    assert_eq!(provisioned.phase, SessionPhase::Provisioning);

    let restarted = Daemon::new(provider.clone(), store.clone(), 1);
    assert_eq!(
        restarted.reconcile().expect("reconcile uncertain record"),
        vec![provisioned.id.clone()]
    );
    assert_eq!(provider.create_calls(), 0);
    assert!(provider.list().expect("no provider resources").is_empty());
    assert_eq!(
        store.all().expect("read reconciled record")[0].phase,
        SessionPhase::Failed
    );
}

#[derive(Clone)]
struct CommitThenFailProvisioningFileStore {
    inner: Arc<FileSessionStore>,
    fail_provisioning_once: Arc<AtomicBool>,
}

#[derive(Clone)]
struct SharedFileSessionStore(Arc<FileSessionStore>);

impl SessionStore for SharedFileSessionStore {
    fn all(&self) -> Result<Vec<remuda_core::SessionRecord>, StoreError> {
        self.0.all()
    }

    fn insert(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        self.0.insert(record)
    }

    fn save(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        self.0.save(record)
    }
}

impl SessionStore for CommitThenFailProvisioningFileStore {
    fn all(&self) -> Result<Vec<remuda_core::SessionRecord>, StoreError> {
        self.inner.all()
    }

    fn insert(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        self.inner.insert(record)
    }

    fn save(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        self.inner.save(record.clone())?;
        if record.phase == SessionPhase::Provisioning
            && self.fail_provisioning_once.swap(false, Ordering::SeqCst)
        {
            return Err(StoreError(
                "injected post-commit file-store failure while persisting Provisioning".into(),
            ));
        }
        Ok(())
    }
}

#[test]
fn reopen_reconciles_a_post_commit_file_provisioning_error_without_creating_a_provider_resource() {
    let state_dir = env::temp_dir().join(format!(
        "remuda-post-commit-file-provisioning-{}",
        SessionId::new()
    ));
    let backing = Arc::new(FileSessionStore::open(&state_dir).expect("open file store"));
    let store = CommitThenFailProvisioningFileStore {
        inner: Arc::clone(&backing),
        fail_provisioning_once: Arc::new(AtomicBool::new(true)),
    };
    let provider = MockProvider::default();
    let first = Daemon::new(provider.clone(), store, 1);

    let result = first.request(&spec(), "post-commit-file-provisioning");

    assert_eq!(result.failure, Some(FailureClass::TransientInfrastructure));
    assert_eq!(provider.create_calls(), 0);
    drop(first);
    drop(backing);

    let reopened_store = FileSessionStore::open(&state_dir).expect("reopen committed file store");
    let provisioned = reopened_store
        .all()
        .expect("read uncertain durable write")
        .into_iter()
        .next()
        .expect("provisioning record was committed before error");
    assert_eq!(provisioned.phase, SessionPhase::Provisioning);

    let restarted = Daemon::new(provider.clone(), reopened_store, 1);
    assert_eq!(
        restarted.reconcile().expect("reconcile reopened record"),
        vec![provisioned.id.clone()]
    );
    assert_eq!(provider.create_calls(), 0);
    assert!(provider.list().expect("no provider resources").is_empty());
    drop(restarted);
    let reconciled_store =
        FileSessionStore::open(&state_dir).expect("reopen reconciled file store");
    assert_eq!(
        reconciled_store.all().expect("read reconciled record")[0].phase,
        SessionPhase::Failed
    );
    fs::remove_dir_all(state_dir).expect("remove temporary file-store state directory");
}

#[test]
fn reopened_file_booting_record_compensates_the_existing_provider_resource() {
    let state_dir = env::temp_dir().join(format!("remuda-file-booting-{}", SessionId::new()));
    let backing = Arc::new(FileSessionStore::open(&state_dir).expect("open file store"));
    let store = SharedFileSessionStore(Arc::clone(&backing));
    let provider = MockProvider::default();
    let first = Daemon::new(provider.clone(), store, 1);
    let record = first
        .request(&declared_workload_spec(), "file-booting-start")
        .value
        .expect("start provider resource");
    let mut booting = record.clone();
    booting.phase = SessionPhase::Booting;
    backing
        .save(booting)
        .expect("persist booting crash boundary");
    drop(first);
    drop(backing);

    let reopened_store = FileSessionStore::open(&state_dir).expect("reopen booting file store");
    let restarted = Daemon::new(provider.clone(), reopened_store, 1);
    assert_eq!(
        restarted
            .reconcile()
            .expect("compensate reopened booting record"),
        vec![record.id.clone()]
    );
    assert!(
        provider
            .list()
            .expect("provider was compensated")
            .is_empty()
    );
    drop(restarted);
    let final_store = FileSessionStore::open(&state_dir).expect("reopen terminal file store");
    assert_eq!(
        final_store.all().expect("read terminal record")[0].phase,
        SessionPhase::Destroyed
    );
    fs::remove_dir_all(state_dir).expect("remove temporary file-store state directory");
}

#[test]
fn reopened_file_stopping_record_resumes_cleanup_of_the_existing_provider_resource() {
    let state_dir = env::temp_dir().join(format!("remuda-file-stopping-{}", SessionId::new()));
    let backing = Arc::new(FileSessionStore::open(&state_dir).expect("open file store"));
    let store = SharedFileSessionStore(Arc::clone(&backing));
    let provider = MockProvider::default();
    let first = Daemon::new(provider.clone(), store, 1);
    let record = first
        .request(&spec(), "file-stopping-start")
        .value
        .expect("start provider resource");
    let mut stopping = record.clone();
    stopping.phase = SessionPhase::Stopping;
    backing
        .save(stopping)
        .expect("persist stopping crash boundary");
    drop(first);
    drop(backing);

    let reopened_store = FileSessionStore::open(&state_dir).expect("reopen stopping file store");
    let restarted = Daemon::new(provider.clone(), reopened_store, 1);
    assert_eq!(
        restarted
            .reconcile()
            .expect("resume reopened stopping record"),
        vec![record.id.clone()]
    );
    assert!(provider.list().expect("provider was cleaned").is_empty());
    drop(restarted);
    let final_store = FileSessionStore::open(&state_dir).expect("reopen terminal file store");
    assert_eq!(
        final_store.all().expect("read terminal record")[0].phase,
        SessionPhase::Destroyed
    );
    fs::remove_dir_all(state_dir).expect("remove temporary file-store state directory");
}

#[test]
fn reopened_file_stopping_record_after_provider_deletion_becomes_destroyed() {
    let state_dir = env::temp_dir().join(format!(
        "remuda-file-stopping-provider-absent-{}",
        SessionId::new()
    ));
    let backing = Arc::new(FileSessionStore::open(&state_dir).expect("open file store"));
    let store = SharedFileSessionStore(Arc::clone(&backing));
    let provider = MockProvider::default();
    let first = Daemon::new(provider.clone(), store, 1);
    let record = first
        .request(&spec(), "file-stopping-provider-absent-start")
        .value
        .expect("start provider resource");
    let mut stopping = record.clone();
    stopping.phase = SessionPhase::Stopping;
    backing
        .save(stopping)
        .expect("persist stopping before provider deletion");
    provider
        .destroy(&record.id)
        .expect("delete provider before terminal save");
    drop(first);
    drop(backing);

    let reopened_store = FileSessionStore::open(&state_dir).expect("reopen stopping file store");
    let restarted = Daemon::new(provider.clone(), reopened_store, 1);
    assert_eq!(
        restarted
            .reconcile()
            .expect("finish cleanup after provider absence"),
        vec![record.id.clone()]
    );
    assert!(provider.list().expect("provider remains absent").is_empty());
    drop(restarted);
    let final_store = FileSessionStore::open(&state_dir).expect("reopen terminal file store");
    assert_eq!(
        final_store.all().expect("read terminal record")[0].phase,
        SessionPhase::Destroyed
    );
    fs::remove_dir_all(state_dir).expect("remove temporary file-store state directory");
}

#[derive(Clone)]
struct CommitThenFailDestroyedFileStore {
    inner: Arc<FileSessionStore>,
    fail_destroyed_once: Arc<AtomicBool>,
}

impl SessionStore for CommitThenFailDestroyedFileStore {
    fn all(&self) -> Result<Vec<remuda_core::SessionRecord>, StoreError> {
        self.inner.all()
    }

    fn insert(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        self.inner.insert(record)
    }

    fn save(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        self.inner.save(record.clone())?;
        if record.phase == SessionPhase::Destroyed
            && self.fail_destroyed_once.swap(false, Ordering::SeqCst)
        {
            return Err(StoreError(
                "injected post-commit file-store failure while persisting Destroyed".into(),
            ));
        }
        Ok(())
    }
}

#[test]
fn reopened_file_committed_destroyed_error_remains_terminal_without_repeated_cleanup() {
    let state_dir = env::temp_dir().join(format!(
        "remuda-post-commit-file-destroyed-{}",
        SessionId::new()
    ));
    let backing = Arc::new(FileSessionStore::open(&state_dir).expect("open file store"));
    let store = CommitThenFailDestroyedFileStore {
        inner: Arc::clone(&backing),
        fail_destroyed_once: Arc::new(AtomicBool::new(true)),
    };
    let provider = MockProvider::default();
    let first = Daemon::new(provider.clone(), store, 1);
    let record = first
        .request(&spec(), "post-commit-file-destroyed-start")
        .value
        .expect("start provider resource");

    let stop = first.stop_and_destroy(&record.id, "post-commit-file-destroyed-stop");

    assert_eq!(stop.failure, Some(FailureClass::TransientInfrastructure));
    assert!(
        provider
            .list()
            .expect("provider was deleted once")
            .is_empty()
    );
    assert_eq!(
        backing.all().expect("read committed terminal record")[0].phase,
        SessionPhase::Destroyed
    );
    drop(first);
    drop(backing);

    let reopened_store = FileSessionStore::open(&state_dir).expect("reopen terminal file store");
    let restarted = Daemon::new(provider.clone(), reopened_store, 1);
    assert!(
        restarted
            .reconcile()
            .expect("reconcile committed terminal file record")
            .is_empty()
    );
    assert!(provider.list().expect("provider remains absent").is_empty());
    drop(restarted);
    let final_store = FileSessionStore::open(&state_dir).expect("reopen stable terminal record");
    assert_eq!(
        final_store.all().expect("read stable terminal record")[0].phase,
        SessionPhase::Destroyed
    );
    fs::remove_dir_all(state_dir).expect("remove temporary file-store state directory");
}

#[derive(Clone)]
struct CommitThenFailBootingStore {
    inner: MemoryStore,
    fail_booting_once: Arc<AtomicBool>,
}

impl Default for CommitThenFailBootingStore {
    fn default() -> Self {
        Self {
            inner: MemoryStore::default(),
            fail_booting_once: Arc::new(AtomicBool::new(true)),
        }
    }
}

impl SessionStore for CommitThenFailBootingStore {
    fn all(&self) -> Result<Vec<remuda_core::SessionRecord>, StoreError> {
        self.inner.all()
    }

    fn insert(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        self.inner.insert(record)
    }

    fn save(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        if record.phase == SessionPhase::Booting
            && self.fail_booting_once.swap(false, Ordering::SeqCst)
        {
            self.inner.save(record)?;
            return Err(StoreError(
                "injected post-commit failure while persisting Booting".into(),
            ));
        }
        self.inner.save(record)
    }
}

#[test]
fn post_commit_booting_error_compensates_the_created_provider_resource_to_destroyed() {
    let provider = MockProvider::default();
    let store = CommitThenFailBootingStore::default();
    let daemon = Daemon::new(provider.clone(), store.clone(), 1);

    let result = daemon.request(&spec(), "post-commit-booting");

    assert_eq!(result.failure, Some(FailureClass::TransientInfrastructure));
    assert!(provider.list().expect("provider is compensated").is_empty());
    assert_eq!(
        store.all().expect("durable compensation result")[0].phase,
        SessionPhase::Destroyed
    );
}

#[derive(Clone)]
struct CommitThenFailStoppingStore {
    inner: MemoryStore,
    fail_stopping_once: Arc<AtomicBool>,
}

impl Default for CommitThenFailStoppingStore {
    fn default() -> Self {
        Self {
            inner: MemoryStore::default(),
            fail_stopping_once: Arc::new(AtomicBool::new(true)),
        }
    }
}

impl SessionStore for CommitThenFailStoppingStore {
    fn all(&self) -> Result<Vec<remuda_core::SessionRecord>, StoreError> {
        self.inner.all()
    }

    fn insert(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        self.inner.insert(record)
    }

    fn save(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        if record.phase == SessionPhase::Stopping
            && self.fail_stopping_once.swap(false, Ordering::SeqCst)
        {
            self.inner.save(record)?;
            return Err(StoreError(
                "injected post-commit failure while persisting Stopping".into(),
            ));
        }
        self.inner.save(record)
    }
}

#[test]
fn restart_retries_cleanup_after_a_post_commit_stopping_error() {
    let provider = MockProvider::default();
    let store = CommitThenFailStoppingStore::default();
    let first = Daemon::new(provider.clone(), store.clone(), 1);
    let record = first
        .request(&spec(), "post-commit-stopping-start")
        .value
        .expect("start accepted");

    let stop = first.stop_and_destroy(&record.id, "post-commit-stopping-stop");

    assert_eq!(stop.failure, Some(FailureClass::TransientInfrastructure));
    assert_eq!(
        store.all().expect("read committed stop intent")[0].phase,
        SessionPhase::Stopping
    );
    assert_eq!(provider.list().expect("provider still exists").len(), 1);

    let restarted = Daemon::new(provider.clone(), store.clone(), 1);
    assert_eq!(
        restarted.reconcile().expect("resume persisted cleanup"),
        vec![record.id]
    );
    assert!(provider.list().expect("provider cleaned").is_empty());
    assert_eq!(
        store.all().expect("read cleanup result")[0].phase,
        SessionPhase::Destroyed
    );
}

#[derive(Clone)]
struct CommitThenFailDestroyedStore {
    inner: MemoryStore,
    fail_destroyed_once: Arc<AtomicBool>,
}

impl Default for CommitThenFailDestroyedStore {
    fn default() -> Self {
        Self {
            inner: MemoryStore::default(),
            fail_destroyed_once: Arc::new(AtomicBool::new(true)),
        }
    }
}

impl SessionStore for CommitThenFailDestroyedStore {
    fn all(&self) -> Result<Vec<remuda_core::SessionRecord>, StoreError> {
        self.inner.all()
    }

    fn insert(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        self.inner.insert(record)
    }

    fn save(&self, record: remuda_core::SessionRecord) -> Result<(), StoreError> {
        if record.phase == SessionPhase::Destroyed
            && self.fail_destroyed_once.swap(false, Ordering::SeqCst)
        {
            self.inner.save(record)?;
            return Err(StoreError(
                "injected post-commit failure while persisting Destroyed".into(),
            ));
        }
        self.inner.save(record)
    }
}

#[test]
fn restart_preserves_a_post_commit_destroyed_record_without_repeating_cleanup() {
    let provider = MockProvider::default();
    let store = CommitThenFailDestroyedStore::default();
    let first = Daemon::new(provider.clone(), store.clone(), 1);
    let record = first
        .request(&spec(), "post-commit-destroyed-start")
        .value
        .expect("start accepted");

    let stop = first.stop_and_destroy(&record.id, "post-commit-destroyed-stop");

    assert_eq!(stop.failure, Some(FailureClass::TransientInfrastructure));
    assert!(
        provider
            .list()
            .expect("provider was deleted once")
            .is_empty()
    );
    assert_eq!(
        store.all().expect("read committed terminal result")[0].phase,
        SessionPhase::Destroyed
    );

    let restarted = Daemon::new(provider.clone(), store.clone(), 1);
    assert!(
        restarted
            .reconcile()
            .expect("reconcile committed terminal record")
            .is_empty()
    );
    assert!(provider.list().expect("provider remains absent").is_empty());
    assert_eq!(
        store.all().expect("terminal record remains")[0].phase,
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
        attach_token_hash: &AttachTokenHash,
    ) -> Result<remuda_core::CreatedSession, remuda_core::ProviderError> {
        let _ = self.inner.create(id, requested, attach_token_hash)?;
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

#[test]
fn declared_workload_without_a_precreation_workspace_contract_creates_nothing() {
    let mock = MockProvider::default();
    let provider = CreateThenFailProvider {
        inner: mock.clone(),
    };
    let daemon = Daemon::new(provider, MemoryStore::default(), 1);

    let result = daemon.request(&declared_workload_spec(), "missing-workspace-contract");

    assert_eq!(result.failure, Some(FailureClass::CapabilityUnsatisfiable));
    assert_eq!(mock.create_calls(), 0);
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
        .create(&session_id, &requested, &attach_token_hash())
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
            attach_token_hash: AttachToken::from_random_bytes([11; 32]).verifier(),
            bootstrap: None,
            durable_launch: None,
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

#[test]
fn restart_reconciliation_cleans_up_incomplete_attach_phases_instead_of_stranding_capacity() {
    let provider = MockProvider::default();
    let store = MemoryStore::default();
    let mut session_ids = Vec::new();
    for phase in [
        SessionPhase::Accepted,
        SessionPhase::GuestReady,
        SessionPhase::Attaching,
        SessionPhase::Attached,
        SessionPhase::Draining,
        SessionPhase::Relocating,
    ] {
        let session_id = SessionId::new();
        let requested = spec();
        let created = provider
            .create(&session_id, &requested, &attach_token_hash())
            .expect("seed created mock resource");
        store
            .insert(SessionRecord {
                id: session_id.clone(),
                attempt_id: requested.attempt_id.clone(),
                idempotency_key: requested.idempotency_key.clone(),
                request_fingerprint: requested.fingerprint(),
                phase,
                provider_resource_id: Some(created.resource_id),
                guest_cwd: Some(created.guest_cwd),
                workspace_root: None,
                attach_token_hash: AttachToken::from_random_bytes([12; 32]).verifier(),
                bootstrap: None,
                durable_launch: None,
                causation_id: format!("restart-{phase:?}"),
            })
            .expect("seed interrupted attach record");
        session_ids.push(session_id);
    }
    let restarted = Daemon::new(provider.clone(), store.clone(), 3);

    let changed = restarted.reconcile().expect("restart reconciliation");

    assert_eq!(changed.len(), session_ids.len());
    assert!(session_ids.iter().all(|id| changed.contains(id)));
    assert!(provider.list().expect("provider cleanup").is_empty());
    assert!(
        store
            .all()
            .expect("durable records")
            .iter()
            .all(|record| record.phase == SessionPhase::Destroyed)
    );
}

#[test]
fn restart_reconciliation_retains_provider_backed_booting_and_running_records() {
    let provider = MockProvider::default();
    let store = MemoryStore::default();
    let mut expected = Vec::new();
    for phase in [SessionPhase::Booting, SessionPhase::Running] {
        let session_id = SessionId::new();
        let requested = spec();
        let created = provider
            .create(&session_id, &requested, &attach_token_hash())
            .expect("seed created Mock resource");
        store
            .insert(SessionRecord {
                id: session_id.clone(),
                attempt_id: requested.attempt_id.clone(),
                idempotency_key: requested.idempotency_key.clone(),
                request_fingerprint: requested.fingerprint(),
                phase,
                provider_resource_id: Some(created.resource_id),
                guest_cwd: Some(created.guest_cwd),
                workspace_root: None,
                attach_token_hash: AttachToken::from_random_bytes([14; 32]).verifier(),
                bootstrap: None,
                durable_launch: None,
                causation_id: format!("restart-retain-{phase:?}"),
            })
            .expect("seed recoverable record");
        expected.push((session_id, phase));
    }
    let restarted = Daemon::new(provider.clone(), store.clone(), 2);

    assert!(
        restarted
            .reconcile()
            .expect("restart reconciliation")
            .is_empty()
    );
    assert_eq!(
        provider.list().expect("provider state").len(),
        expected.len()
    );
    for (id, phase) in expected {
        assert_eq!(
            store
                .all()
                .expect("durable records")
                .into_iter()
                .find(|record| record.id == id)
                .expect("retained record")
                .phase,
            phase
        );
    }
}

#[test]
fn restart_reconciliation_records_destroyed_after_provider_absence_during_stopping() {
    let provider = MockProvider::default();
    let store = MemoryStore::default();
    let session_id = SessionId::new();
    let requested = spec();
    let bootstrap = BootstrapMetadata::new(
        "bootstrap-stopping",
        1,
        AbsoluteGuestPath::parse("/private/remuda/bootstrap").expect("safe private target"),
        BootstrapDeliveryStatus::Delivered,
    )
    .expect("valid redacted bootstrap metadata");
    store
        .insert(SessionRecord {
            id: session_id.clone(),
            attempt_id: requested.attempt_id.clone(),
            idempotency_key: requested.idempotency_key.clone(),
            request_fingerprint: requested.fingerprint(),
            phase: SessionPhase::Stopping,
            provider_resource_id: Some("missing-after-stop".into()),
            guest_cwd: Some("/workspace".into()),
            workspace_root: None,
            attach_token_hash: AttachToken::from_random_bytes([15; 32]).verifier(),
            bootstrap: Some(bootstrap),
            durable_launch: None,
            causation_id: "restart-stopping".into(),
        })
        .expect("seed stopping record with absent provider resource");
    let restarted = Daemon::new(provider, store.clone(), 1);

    assert_eq!(
        restarted.reconcile().expect("restart reconciliation"),
        vec![session_id]
    );
    let record = store
        .all()
        .expect("durable record")
        .into_iter()
        .next()
        .expect("one record");
    assert_eq!(record.phase, SessionPhase::Destroyed);
    assert_eq!(
        record
            .bootstrap
            .expect("bootstrap metadata")
            .delivery_status,
        BootstrapDeliveryStatus::Removed
    );
}

#[test]
fn stop_is_idempotent_for_an_evicted_capacity_released_record() {
    let provider = MockProvider::default();
    let store = MemoryStore::default();
    let session_id = SessionId::new();
    let requested = spec();
    store
        .insert(SessionRecord {
            id: session_id.clone(),
            attempt_id: requested.attempt_id.clone(),
            idempotency_key: requested.idempotency_key.clone(),
            request_fingerprint: requested.fingerprint(),
            phase: SessionPhase::Evicted,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: None,
            attach_token_hash: AttachToken::from_random_bytes([16; 32]).verifier(),
            bootstrap: None,
            durable_launch: None,
            causation_id: "evicted-terminal".into(),
        })
        .expect("seed evicted record");
    let daemon = Daemon::new(provider.clone(), store, 1);

    let result = daemon.stop_and_destroy(&session_id, "stop-evicted");

    assert_eq!(
        result.value.expect("idempotent terminal result").phase,
        SessionPhase::Evicted
    );
    assert_eq!(provider.create_calls(), 0);
    assert!(provider.list().expect("provider state").is_empty());
}

#[test]
fn stop_compensates_every_capacity_consuming_nonterminal_phase() {
    for phase in [
        SessionPhase::Accepted,
        SessionPhase::Provisioning,
        SessionPhase::Booting,
        SessionPhase::GuestReady,
        SessionPhase::Attaching,
        SessionPhase::Attached,
        SessionPhase::Running,
        SessionPhase::Draining,
        SessionPhase::Relocating,
        SessionPhase::Stopping,
    ] {
        let provider = MockProvider::default();
        let store = MemoryStore::default();
        let session_id = SessionId::new();
        let requested = spec();
        let created = (phase != SessionPhase::Accepted).then(|| {
            provider
                .create(&session_id, &requested, &attach_token_hash())
                .expect("seed Mock resource")
        });
        store
            .insert(SessionRecord {
                id: session_id.clone(),
                attempt_id: requested.attempt_id.clone(),
                idempotency_key: requested.idempotency_key.clone(),
                request_fingerprint: requested.fingerprint(),
                phase,
                provider_resource_id: created.as_ref().map(|created| created.resource_id.clone()),
                guest_cwd: created.as_ref().map(|created| created.guest_cwd.clone()),
                workspace_root: None,
                attach_token_hash: AttachToken::from_random_bytes([13; 32]).verifier(),
                bootstrap: None,
                durable_launch: None,
                causation_id: format!("stop-from-{phase:?}"),
            })
            .expect("seed durable phase");
        let daemon = Daemon::new(provider.clone(), store, 1);

        let result = daemon.stop_and_destroy(&session_id, format!("stop-{phase:?}"));

        assert_eq!(
            result.value.expect("terminal stop result").phase,
            SessionPhase::Destroyed,
            "stop must compensate {phase:?}"
        );
        assert!(
            provider.list().expect("provider cleanup").is_empty(),
            "stop from {phase:?} must leave no provider resource"
        );
    }
}
