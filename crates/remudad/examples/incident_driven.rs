//! A runnable tour of the failure modes Remuda is designed to make boring.

use remuda_core::{
    AttemptId, CapabilitySet, Durability, FailureClass, Isolation, SessionPhase, SessionSpec,
};
use remudad::{Daemon, MemoryStore, MockProvider};

fn request(xcode: &str) -> SessionSpec {
    let attempt_id = AttemptId::new();
    SessionSpec {
        idempotency_key: format!("example.{}", attempt_id.as_str()),
        attempt_id,
        image_digest: "ghcr.io/example/remuda-macos@sha256:6f1d9e".into(),
        required_capabilities: CapabilitySet::new()
            .with_fact("os", "darwin")
            .with_fact("xcode", xcode)
            .with_fact("simulator", "ios-18")
            .with_isolation(Isolation::Vm)
            .with_durability(Durability::Durable),
        workspace_root: None,
        relocatable: false,
        workload: None,
        bootstrap: None,
    }
}

fn main() {
    let provider = MockProvider::default();
    let store = MemoryStore::default();
    let daemon = Daemon::new(provider.clone(), store.clone(), 2);

    println!("SCENARIO 1 — fail closed before touching the provider");
    let incompatible = daemon.request(&request("15.4"), "pull-request-421");
    assert_eq!(
        incompatible.failure,
        Some(FailureClass::CapabilityUnsatisfiable)
    );
    println!(
        "  requested Xcode 15.4: {:?}; provider creates: {}",
        incompatible.failure,
        provider.create_calls()
    );

    println!("\nSCENARIO 2 — enforce the Mac host's two-VM budget");
    let first = daemon
        .request(&request("16.4"), "pull-request-422")
        .value
        .expect("first slot is available");
    let second = daemon
        .request(&request("16.4"), "pull-request-423")
        .value
        .expect("second slot is available");
    let overflow = daemon.request(&request("16.4"), "pull-request-424");
    assert_eq!(overflow.failure, Some(FailureClass::CapacityBusy));
    println!(
        "  sessions: 2; third request: {:?}; provider creates: {}",
        overflow.failure,
        provider.create_calls()
    );

    println!("\nSCENARIO 3 — restart and reconcile against provider reality");
    let restarted = Daemon::new(provider.clone(), store.clone(), 2);
    assert!(
        restarted
            .reconcile()
            .expect("provider is readable")
            .is_empty()
    );
    println!("  clean restart: both live sessions were rehydrated; no duplicate VMs");

    assert!(provider.evict(&first.id).expect("mock provider is healthy"));
    let repaired = restarted.reconcile().expect("provider is readable");
    assert_eq!(repaired, vec![first.id.clone()]);
    let first_phase = restarted
        .sessions()
        .expect("store is readable")
        .into_iter()
        .find(|record| record.id == first.id)
        .expect("record exists")
        .phase;
    assert_eq!(first_phase, SessionPhase::Failed);
    println!(
        "  external VM loss: {} changed to {:?}; no blind wait and no duplicate VM",
        first.id, first_phase
    );

    println!("\nSCENARIO 4 — idempotent cleanup returns scarce capacity");
    let stopped = restarted
        .stop_and_destroy(&second.id, "pull-request-423-complete")
        .value
        .expect("graceful cleanup succeeds");
    assert_eq!(stopped.phase, SessionPhase::Destroyed);
    assert!(
        restarted
            .stop_and_destroy(&second.id, "cleanup-retry")
            .value
            .is_some(),
        "cleanup retry is idempotent"
    );
    let replacement = restarted
        .request(&request("16.4"), "pull-request-425")
        .value
        .expect("capacity was returned");
    println!(
        "  cleanup retry: safe; replacement session {} admitted immediately",
        replacement.id
    );
}
