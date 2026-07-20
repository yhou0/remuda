use crate::{SessionStore, StoreError};
use remuda_core::{
    CreatedSession, FailureClass, OperationResult, Provider, ProviderError, SessionId,
    SessionPhase, SessionRecord, SessionSpec,
};
use std::collections::BTreeSet;

/// The single host-local admission and lifecycle owner.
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

    /// Returns non-secret provider checks for the local host.
    #[must_use]
    pub fn doctor(&self) -> Vec<remuda_core::DoctorCheck> {
        self.provider.doctor()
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
                "provider does not exactly satisfy requested capabilities",
            );
        }
        let active = match self.store.all() {
            Ok(records) => records
                .into_iter()
                .filter(|record| record.phase.consumes_capacity())
                .count(),
            Err(error) => return store_failure(causation_id, error),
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
            return store_failure(causation_id, error);
        }
        match self.provider.create(&record.id, spec) {
            Ok(CreatedSession {
                resource_id,
                guest_cwd,
            }) => {
                record.phase = SessionPhase::Running;
                record.provider_resource_id = Some(resource_id);
                record.guest_cwd = Some(guest_cwd);
                match self.store.save(record.clone()) {
                    Ok(()) => OperationResult::success(record, causation_id),
                    Err(error) => store_failure(causation_id, error),
                }
            }
            Err(error) => {
                record.phase = SessionPhase::Failed;
                let _ = self.store.save(record);
                provider_failure(causation_id, error)
            }
        }
    }

    /// Returns durable records for the `ps` API.
    ///
    /// # Errors
    ///
    /// Returns an error when the durable store cannot be read.
    pub fn sessions(&self) -> Result<Vec<SessionRecord>, StoreError> {
        self.store.all()
    }

    /// Stops and idempotently destroys a running session, returning its capacity slot.
    pub fn stop_and_destroy(
        &self,
        id: &SessionId,
        causation_id: impl Into<String>,
    ) -> OperationResult<SessionRecord> {
        let causation_id = causation_id.into();
        let mut record = match self.find(id) {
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
            return store_failure(causation_id, error);
        }
        if let Err(error) = self.provider.stop(id) {
            return provider_failure(causation_id, error);
        }
        if let Err(error) = self.provider.destroy(id) {
            return provider_failure(causation_id, error);
        }
        record.phase = SessionPhase::Destroyed;
        match self.store.save(record.clone()) {
            Ok(()) => OperationResult::success(record, causation_id),
            Err(error) => store_failure(causation_id, error),
        }
    }

    /// Marks durable active records failed when provider reality lacks their resource.
    ///
    /// # Errors
    ///
    /// Returns an error when provider reality or durable records cannot be read or updated.
    pub fn reconcile(&self) -> Result<Vec<SessionId>, StoreError> {
        let provider_ids: BTreeSet<_> = self
            .provider
            .list()
            .map_err(provider_store_error)?
            .into_iter()
            .map(|session| session.id)
            .collect();
        let mut changed = Vec::new();
        for mut record in self.store.all()? {
            if record.phase.consumes_capacity() && !provider_ids.contains(&record.id) {
                record.phase = SessionPhase::Failed;
                self.store.save(record.clone())?;
                changed.push(record.id);
            }
        }
        Ok(changed)
    }

    fn find(&self, id: &SessionId) -> Result<SessionRecord, StoreError> {
        self.store
            .all()?
            .into_iter()
            .find(|record| &record.id == id)
            .ok_or_else(|| StoreError("session does not exist".into()))
    }
}

fn store_failure<T>(causation_id: String, error: StoreError) -> OperationResult<T> {
    OperationResult::failure(FailureClass::TransientInfrastructure, causation_id, error.0)
}

fn provider_failure<T>(causation_id: String, error: ProviderError) -> OperationResult<T> {
    OperationResult::failure(
        classify_provider_error(&error),
        causation_id,
        provider_evidence(error),
    )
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

fn provider_store_error(error: ProviderError) -> StoreError {
    StoreError(provider_evidence(error))
}
