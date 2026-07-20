use super::*;
use remuda_core::{CapabilitySet, FailureClass, SessionPhase, SessionSpec};

fn spec() -> SessionSpec {
    SessionSpec {
        image_digest: "ghcr.io/example/macos@sha256:abc123".into(),
        required_capabilities: CapabilitySet::new().with_fact("os", "darwin"),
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
