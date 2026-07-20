use remuda_core::{
    CapabilitySet, CreatedSession, DoctorCheck, Durability, Isolation, Provider, ProviderError,
    ProviderEvent, ProviderSession, SessionId, SessionPhase, SessionSpec,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Stateful deterministic provider for local use, examples, and transport integration tests.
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

    /// Returns observed create calls, making zero-side-effect admission testable.
    #[must_use]
    pub fn create_calls(&self) -> usize {
        self.state.create_calls.load(Ordering::Relaxed)
    }

    /// Simulates a provider-side loss, such as host failure or manual deletion.
    ///
    /// # Errors
    ///
    /// Returns an availability error when the mock's shared state is poisoned.
    pub fn evict(&self, id: &SessionId) -> Result<bool, ProviderError> {
        Ok(self
            .state
            .sessions
            .lock()
            .map_err(lock_error)?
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
    fn doctor(&self) -> Vec<DoctorCheck> {
        vec![DoctorCheck {
            name: "mock provider".into(),
            passed: true,
            evidence: "no external resources required".into(),
        }]
    }
    fn create(&self, id: &SessionId, _spec: &SessionSpec) -> Result<CreatedSession, ProviderError> {
        self.state.create_calls.fetch_add(1, Ordering::Relaxed);
        self.state.sessions.lock().map_err(lock_error)?.insert(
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
        self.state
            .sessions
            .lock()
            .map_err(lock_error)?
            .contains_key(id)
            .then_some(())
            .ok_or(ProviderError::NotFound)
    }
    fn destroy(&self, id: &SessionId) -> Result<(), ProviderError> {
        self.state.sessions.lock().map_err(lock_error)?.remove(id);
        Ok(())
    }
    fn list(&self) -> Result<Vec<ProviderSession>, ProviderError> {
        Ok(self
            .state
            .sessions
            .lock()
            .map_err(lock_error)?
            .values()
            .cloned()
            .collect())
    }
    fn poll_events(&self) -> Result<Vec<ProviderEvent>, ProviderError> {
        Ok(vec![])
    }
}

fn lock_error<T>(_error: std::sync::PoisonError<T>) -> ProviderError {
    ProviderError::Unavailable("mock provider lock poisoned".into())
}
