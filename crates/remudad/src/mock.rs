use remuda_core::{
    AttemptId, BootstrapDelivery, BootstrapDeliveryStatus, BootstrapMetadata, BootstrapSecret,
    CapabilitySet, CreatedSession, DoctorCheck, Durability, Isolation, Provider,
    ProviderAttachment, ProviderError, ProviderEvent, ProviderSession, SessionId, SessionPhase,
    SessionSpec,
};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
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
    bootstrap_deliveries: Mutex<BTreeMap<SessionId, BootstrapMetadata>>,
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
                bootstrap_deliveries: Mutex::new(BTreeMap::new()),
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

    /// Returns redacted bootstrap delivery metadata retained by the Mock delivery seam.
    ///
    /// The Mock never retains bootstrap bytes, so tests can assert this state without exposing a
    /// payload to provider state.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::Unavailable`] if the Mock state lock is poisoned.
    pub fn bootstrap_delivery(
        &self,
        id: &SessionId,
    ) -> Result<Option<BootstrapMetadata>, ProviderError> {
        Ok(self
            .state
            .bootstrap_deliveries
            .lock()
            .map_err(lock_error)?
            .get(id)
            .cloned())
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
    fn declared_guest_workspace(
        &self,
        _spec: &SessionSpec,
    ) -> Result<remuda_core::AbsoluteGuestPath, ProviderError> {
        remuda_core::AbsoluteGuestPath::parse("/workspace")
            .map_err(|_| ProviderError::InvalidRequest("mock guest workspace is invalid".into()))
    }
    fn create(
        &self,
        id: &SessionId,
        _spec: &SessionSpec,
        _attach_token_hash: &remuda_core::AttachTokenHash,
    ) -> Result<CreatedSession, ProviderError> {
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
            relay_ready: false,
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
        self.state
            .bootstrap_deliveries
            .lock()
            .map_err(lock_error)?
            .remove(id);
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
    fn attach(
        &self,
        id: &SessionId,
        attempt_id: &AttemptId,
        _launch: Option<&remuda_core::DurableLaunch>,
        _attach_token: &remuda_core::AttachToken,
    ) -> Result<ProviderAttachment, ProviderError> {
        if !self
            .state
            .sessions
            .lock()
            .map_err(lock_error)?
            .contains_key(id)
        {
            return Err(ProviderError::NotFound);
        }
        let (stream, worker) = UnixStream::pair().map_err(|error| {
            ProviderError::Unavailable(format!("create mock workload stream: {error}"))
        })?;
        std::thread::spawn(move || echo_workload(worker));
        Ok(ProviderAttachment {
            attempt_id: attempt_id.clone(),
            stream,
        })
    }
    fn deliver_bootstrap(
        &self,
        id: &SessionId,
        secret: &BootstrapSecret,
    ) -> Result<BootstrapDelivery, ProviderError> {
        if !self
            .state
            .sessions
            .lock()
            .map_err(lock_error)?
            .contains_key(id)
        {
            return Err(ProviderError::NotFound);
        }
        if secret.bytes().as_bytes().is_empty() {
            return Err(ProviderError::InvalidRequest(
                "bootstrap payload must not be empty".into(),
            ));
        }
        let mut metadata = secret.metadata();
        metadata.delivery_status = BootstrapDeliveryStatus::Delivered;
        self.state
            .bootstrap_deliveries
            .lock()
            .map_err(lock_error)?
            .insert(id.clone(), metadata.clone());
        Ok(BootstrapDelivery {
            id: metadata.id,
            guest_path: metadata.guest_path,
        })
    }
    fn remove_bootstrap(
        &self,
        id: &SessionId,
        _metadata: &BootstrapMetadata,
    ) -> Result<(), ProviderError> {
        self.state
            .bootstrap_deliveries
            .lock()
            .map_err(lock_error)?
            .remove(id);
        Ok(())
    }
}

fn echo_workload(mut stream: UnixStream) {
    let Ok(mut reader) = stream.try_clone() else {
        return;
    };
    let mut buffer = [0_u8; 8192];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(length) if stream.write_all(&buffer[..length]).is_err() => return,
            Ok(_) => {}
        }
    }
}

fn lock_error<T>(_error: std::sync::PoisonError<T>) -> ProviderError {
    ProviderError::Unavailable("mock provider lock poisoned".into())
}
