use crate::{
    SessionStore, StoreError, WorkspaceEntry, WorkspaceError, WorkspaceMetadata, WorkspaceReader,
};
use remuda_core::{
    CreatedSession, FailureClass, OperationResult, Provider, ProviderError, SessionId,
    SessionPhase, SessionRecord, SessionSpec, WorkspacePath,
};
use std::collections::BTreeSet;
use std::sync::Mutex;

/// The single host-local admission and lifecycle owner.
pub struct Daemon<P, S> {
    provider: P,
    store: S,
    max_sessions: usize,
    admission_lock: Mutex<()>,
}

/// Failure while resolving the workspace authority for one durable session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkspaceAccessError {
    /// The durable session record is absent.
    SessionNotFound,
    /// The durable session does not grant a host workspace root.
    WorkspaceNotGranted,
    /// The durable store could not be read.
    StoreUnavailable,
    /// A descriptor-safe workspace operation failed.
    Workspace(WorkspaceError),
}

impl<P: Provider, S: SessionStore> Daemon<P, S> {
    /// Creates a daemon with a provider-specific capacity limit.
    #[must_use]
    pub const fn new(provider: P, store: S, max_sessions: usize) -> Self {
        Self {
            provider,
            store,
            max_sessions,
            admission_lock: Mutex::new(()),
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
        let Ok(_admission_guard) = self.admission_lock.lock() else {
            return OperationResult::failure(
                FailureClass::TransientInfrastructure,
                causation_id,
                "admission lock is unavailable",
            );
        };
        let records = match self.store.all() {
            Ok(records) => records,
            Err(error) => return store_failure(causation_id, error),
        };
        let fingerprint = spec.fingerprint();
        if let Some(existing) = records
            .iter()
            .find(|record| record.idempotency_key == spec.idempotency_key)
        {
            if existing.attempt_id == spec.attempt_id && existing.request_fingerprint == fingerprint
            {
                return OperationResult::success(existing.clone(), causation_id);
            }
            return OperationResult::failure(
                FailureClass::AuthorActionable,
                causation_id,
                "idempotency key is already bound to a different immutable request",
            );
        }
        if let Some(workspace_root) = &spec.workspace_root {
            if let Err(error) = WorkspaceReader::open(workspace_root.as_path()) {
                return OperationResult::failure(
                    FailureClass::AuthorActionable,
                    causation_id,
                    error.to_string(),
                );
            }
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
        let active = records
            .iter()
            .filter(|record| record.phase.consumes_capacity())
            .count();
        if active >= self.max_sessions {
            return OperationResult::failure(
                FailureClass::CapacityBusy,
                causation_id,
                "host-local session capacity is exhausted",
            );
        }

        let mut record = SessionRecord {
            id: SessionId::new(),
            attempt_id: spec.attempt_id.clone(),
            idempotency_key: spec.idempotency_key.clone(),
            request_fingerprint: fingerprint,
            phase: SessionPhase::Accepted,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: spec.workspace_root.clone(),
            causation_id: causation_id.clone(),
        };
        if let Err(error) = self.store.insert(record.clone()) {
            return store_failure(causation_id, error);
        }
        record.phase = SessionPhase::Provisioning;
        if let Err(error) = self.store.save(record.clone()) {
            return store_failure(causation_id, error);
        }
        match self.provider.create(&record.id, spec) {
            Ok(CreatedSession {
                resource_id,
                guest_cwd,
            }) => {
                record.phase = SessionPhase::Booting;
                record.provider_resource_id = Some(resource_id);
                record.guest_cwd = Some(guest_cwd);
                match self.store.save(record.clone()) {
                    Ok(()) => OperationResult::success(record, causation_id),
                    Err(error) => {
                        self.compensate_after_booting_save_failure(record, causation_id, error)
                    }
                }
            }
            Err(error) => self.compensate_after_create_error(record, causation_id, error),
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

    /// Lists bounded entries below a session's durable host-workspace authority.
    ///
    /// # Errors
    ///
    /// Returns a typed access error when the session authority or descriptor operation is absent.
    pub fn list_workspace(
        &self,
        id: &SessionId,
        path: &WorkspacePath,
        maximum_entries: usize,
    ) -> Result<Vec<WorkspaceEntry>, WorkspaceAccessError> {
        self.workspace_reader(id)?
            .list(path, maximum_entries)
            .map_err(WorkspaceAccessError::Workspace)
    }

    /// Returns metadata below a session's durable host-workspace authority.
    ///
    /// # Errors
    ///
    /// Returns a typed access error when the session authority or descriptor operation is absent.
    pub fn stat_workspace(
        &self,
        id: &SessionId,
        path: &WorkspacePath,
    ) -> Result<WorkspaceMetadata, WorkspaceAccessError> {
        self.workspace_reader(id)?
            .stat(path)
            .map_err(WorkspaceAccessError::Workspace)
    }

    /// Reads bounded bytes below a session's durable host-workspace authority.
    ///
    /// # Errors
    ///
    /// Returns a typed access error when the session authority or descriptor operation is absent.
    pub fn read_workspace(
        &self,
        id: &SessionId,
        path: &WorkspacePath,
        offset: u64,
        byte_limit: u64,
    ) -> Result<Vec<u8>, WorkspaceAccessError> {
        self.workspace_reader(id)?
            .read(path, offset, byte_limit)
            .map_err(WorkspaceAccessError::Workspace)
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
        if matches!(record.phase, SessionPhase::Destroyed | SessionPhase::Failed) {
            return OperationResult::success(record, causation_id);
        }
        let needs_provider_cleanup = record.phase != SessionPhase::Accepted;
        if record.phase != SessionPhase::Stopping
            && !record.phase.can_transition_to(SessionPhase::Stopping)
        {
            return OperationResult::failure(
                FailureClass::AuthorActionable,
                causation_id,
                format!("session cannot stop from phase {:?}", record.phase),
            );
        }
        if record.phase != SessionPhase::Stopping {
            record.phase = SessionPhase::Stopping;
            if let Err(error) = self.store.save(record.clone()) {
                return store_failure(causation_id, error);
            }
        }
        if needs_provider_cleanup {
            if let Err(error) = self.cleanup_provider_resource(id) {
                return provider_failure(causation_id, error);
            }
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
            if matches!(
                record.phase,
                SessionPhase::Provisioning | SessionPhase::Stopping
            ) && provider_ids.contains(&record.id)
            {
                record.phase = SessionPhase::Stopping;
                self.store.save(record.clone())?;
                self.cleanup_provider_resource(&record.id)
                    .map_err(provider_store_error)?;
                record.phase = SessionPhase::Destroyed;
                self.store.save(record.clone())?;
                changed.push(record.id);
            } else if record.phase.consumes_capacity() && !provider_ids.contains(&record.id) {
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

    fn workspace_reader(&self, id: &SessionId) -> Result<WorkspaceReader, WorkspaceAccessError> {
        let record = self
            .store
            .all()
            .map_err(|_| WorkspaceAccessError::StoreUnavailable)?
            .into_iter()
            .find(|record| &record.id == id)
            .ok_or(WorkspaceAccessError::SessionNotFound)?;
        let workspace_root = record
            .workspace_root
            .ok_or(WorkspaceAccessError::WorkspaceNotGranted)?;
        WorkspaceReader::open(workspace_root.as_path()).map_err(WorkspaceAccessError::Workspace)
    }

    fn compensate_after_booting_save_failure(
        &self,
        mut record: SessionRecord,
        causation_id: String,
        persistence_error: StoreError,
    ) -> OperationResult<SessionRecord> {
        record.phase = SessionPhase::Stopping;
        let _ = self.store.save(record.clone());
        if let Err(error) = self.cleanup_provider_resource(&record.id) {
            return provider_failure(causation_id, error);
        }
        record.phase = SessionPhase::Destroyed;
        match self.store.save(record) {
            Ok(()) => store_failure(causation_id, persistence_error),
            Err(error) => store_failure(causation_id, error),
        }
    }

    fn compensate_after_create_error(
        &self,
        mut record: SessionRecord,
        causation_id: String,
        create_error: ProviderError,
    ) -> OperationResult<SessionRecord> {
        record.phase = SessionPhase::Stopping;
        let _ = self.store.save(record.clone());
        if let Err(error) = self.cleanup_provider_resource(&record.id) {
            return provider_failure(causation_id, error);
        }
        record.phase = SessionPhase::Destroyed;
        if let Err(error) = self.store.save(record) {
            return store_failure(causation_id, error);
        }
        provider_failure(causation_id, create_error)
    }

    fn cleanup_provider_resource(&self, id: &SessionId) -> Result<(), ProviderError> {
        match self.provider.stop(id) {
            Ok(()) | Err(ProviderError::NotFound) => {}
            Err(error) => return Err(error),
        }
        match self.provider.destroy(id) {
            Ok(()) | Err(ProviderError::NotFound) => Ok(()),
            Err(error) => Err(error),
        }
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
