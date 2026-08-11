use crate::token::generate_attach_token;
use crate::{
    SessionStore, StoreError, WorkspaceEntry, WorkspaceError, WorkspaceMetadata, WorkspaceReader,
};
use remuda_core::{
    AbsoluteGuestPath, AttachToken, AttemptId, BootstrapDeliveryStatus, BootstrapSecret,
    CreatedSession, DurableLaunch, DurableLaunchStatus, DurableWorkload, FailureClass,
    LAUNCH_DESCRIPTOR_VERSION_V1, OperationResult, Provider, ProviderAttachment, ProviderError,
    RELAY_PROTOCOL_VERSION_V1, SessionId, SessionPhase, SessionRecord, SessionSpec, WorkspacePath,
};
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The single host-local admission and lifecycle owner.
pub struct Daemon<P, S> {
    provider: P,
    store: S,
    max_sessions: usize,
    attach_idle_timeout: Option<Duration>,
    lifecycle_lock: Mutex<()>,
    attach_token_cache: Mutex<BTreeMap<SessionId, AttachToken>>,
    bootstrap_secret_cache: Mutex<BTreeMap<SessionId, BootstrapSecret>>,
}

/// A daemon-authorized workload stream with the final durable record.
pub struct AttachedSession {
    /// The record after the authenticated producer acknowledgement was persisted.
    pub record: SessionRecord,
    /// The provider-owned duplex stream to bridge until either party closes it.
    pub stream: UnixStream,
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
            attach_idle_timeout: None,
            lifecycle_lock: Mutex::new(()),
            attach_token_cache: Mutex::new(BTreeMap::new()),
            bootstrap_secret_cache: Mutex::new(BTreeMap::new()),
        }
    }

    /// Sets an optional transport-level idle timeout for attached workload streams.
    ///
    /// The default is `None`: a silent but healthy stream remains attached until the
    /// caller cancels it, a peer closes, or a higher-level liveness policy intervenes.
    #[must_use]
    pub fn with_attach_idle_timeout(mut self, timeout: Option<Duration>) -> Self {
        self.attach_idle_timeout = timeout;
        self
    }

    pub(crate) fn attach_idle_timeout(&self) -> Option<Duration> {
        self.attach_idle_timeout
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
        if spec
            .bootstrap
            .as_ref()
            .is_some_and(|bootstrap| bootstrap.is_expired_at(now_epoch_millis()))
        {
            return OperationResult::failure(
                FailureClass::AuthorActionable,
                causation_id,
                "bootstrap payload expired before admission",
            );
        }
        let Ok(_lifecycle_guard) = self.lifecycle_lock.lock() else {
            return OperationResult::failure(
                FailureClass::TransientInfrastructure,
                causation_id,
                "lifecycle lock is unavailable",
            );
        };
        let fingerprint = spec.fingerprint();
        let existing = match self.store.get_by_idempotency(&spec.idempotency_key) {
            Ok(record) => record,
            Err(error) => return store_failure(causation_id, error),
        };
        if let Some(existing) = existing {
            if existing.attempt_id == spec.attempt_id && existing.request_fingerprint == fingerprint
            {
                return OperationResult::success(existing, causation_id);
            }
            return OperationResult::failure(
                FailureClass::AuthorActionable,
                causation_id,
                "idempotency key is already bound to a different immutable request",
            );
        }
        let existing_attempt = match self.store.get_by_attempt(&spec.attempt_id) {
            Ok(record) => record,
            Err(error) => return store_failure(causation_id, error),
        };
        if existing_attempt.is_some() {
            return OperationResult::failure(
                FailureClass::AuthorActionable,
                causation_id,
                "attempt ID is already bound to a different immutable request",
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
        let records = match self.store.all() {
            Ok(records) => records,
            Err(error) => return store_failure(causation_id, error),
        };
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

        self.reserve_and_provision(spec, fingerprint, causation_id)
    }

    fn reserve_and_provision(
        &self,
        spec: &SessionSpec,
        fingerprint: String,
        causation_id: String,
    ) -> OperationResult<SessionRecord> {
        let session_id = SessionId::new();
        let durable_launch = match spec.workload.as_ref() {
            Some(workload) => {
                let guest_workspace = match self.provider.declared_guest_workspace(spec) {
                    Ok(workspace) => workspace,
                    Err(error) => return provider_failure(causation_id, error),
                };
                match DurableLaunch::new(
                    DurableWorkload::DeclaredV1(workload.clone()),
                    LAUNCH_DESCRIPTOR_VERSION_V1,
                    RELAY_PROTOCOL_VERSION_V1,
                    format!("relay-{}", session_id.as_str()),
                    guest_workspace,
                    DurableLaunchStatus::NotStarted,
                ) {
                    Ok(launch) => Some(launch),
                    Err(_) => {
                        return OperationResult::failure(
                            FailureClass::AuthorActionable,
                            causation_id,
                            "declared workload launch facts are invalid",
                        );
                    }
                }
            }
            None => None,
        };
        let attach_token = match generate_attach_token() {
            Ok(token) => token,
            Err(error) => {
                return OperationResult::failure(
                    FailureClass::TransientInfrastructure,
                    causation_id,
                    error,
                );
            }
        };
        let mut record = SessionRecord {
            id: session_id,
            attempt_id: spec.attempt_id.clone(),
            idempotency_key: spec.idempotency_key.clone(),
            request_fingerprint: fingerprint,
            phase: SessionPhase::Accepted,
            provider_resource_id: None,
            guest_cwd: None,
            workspace_root: spec.workspace_root.clone(),
            attach_token_hash: attach_token.verifier(),
            bootstrap: spec.bootstrap.as_ref().map(BootstrapSecret::metadata),
            durable_launch,
            causation_id: causation_id.clone(),
        };
        if let Err(error) = self.store.insert(record.clone()) {
            return store_failure(causation_id, error);
        }
        record.phase = SessionPhase::Provisioning;
        if let Some(launch) = record.durable_launch.as_mut() {
            launch.status = DurableLaunchStatus::Starting;
        }
        if let Err(error) = self.store.save(record.clone()) {
            return store_failure(causation_id, error);
        }
        match self
            .provider
            .create(&record.id, spec, &record.attach_token_hash)
        {
            Ok(CreatedSession {
                resource_id,
                guest_cwd,
                relay_ready,
            }) => {
                record.phase = SessionPhase::Booting;
                record.provider_resource_id = Some(resource_id);
                record.guest_cwd = Some(guest_cwd);
                if relay_ready {
                    if let Some(launch) = record.durable_launch.as_mut() {
                        launch.status = DurableLaunchStatus::Ready;
                    }
                }
                match self.store.save(record.clone()) {
                    Ok(()) => match self.cache_initial_credentials(
                        &record.id,
                        attach_token,
                        spec.bootstrap.clone(),
                    ) {
                        Ok(()) => OperationResult::success(record, causation_id),
                        Err(error) => {
                            self.compensate_after_booting_save_failure(record, causation_id, error)
                        }
                    },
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

    /// Returns the initial attachment credential once, then removes it from daemon memory.
    ///
    /// The durable store contains only its verifier, so callers must retain the credential from
    /// their initial successful `StartSession` response to reattach after a daemon restart.
    #[must_use]
    pub(crate) fn take_issued_attach_token(&self, id: &SessionId) -> Option<AttachToken> {
        self.attach_token_cache
            .lock()
            .ok()
            .and_then(|mut tokens| tokens.remove(id))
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

    /// Authenticates and opens a provider workload stream for exactly one immutable attempt.
    ///
    /// The stream is returned only after `GuestReady`, `Attaching`, `Attached`, and `Running`
    /// have been durably advanced in order, and after the provider acknowledges the same attempt.
    pub fn attach(
        &self,
        id: &SessionId,
        attempt_id: &AttemptId,
        token: &AttachToken,
        causation_id: impl Into<String>,
    ) -> OperationResult<AttachedSession> {
        let causation_id = causation_id.into();
        let Ok(_lifecycle_guard) = self.lifecycle_lock.lock() else {
            return OperationResult::failure(
                FailureClass::TransientInfrastructure,
                causation_id,
                "lifecycle lock is unavailable",
            );
        };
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
        if &record.attempt_id != attempt_id {
            return OperationResult::failure(
                FailureClass::AuthorActionable,
                causation_id,
                "attach attempt does not match the durable session attempt",
            );
        }
        if !record.attach_token_hash.matches(token) {
            return OperationResult::failure(
                FailureClass::AuthorActionable,
                causation_id,
                "attach credential is not authorized for this session",
            );
        }
        if !matches!(record.phase, SessionPhase::Booting | SessionPhase::Running) {
            return OperationResult::failure(
                FailureClass::AuthorActionable,
                causation_id,
                format!("session cannot attach from phase {:?}", record.phase),
            );
        }
        if let Err(evidence) = self.ensure_bootstrap_is_attachable(&record) {
            return self.abort_attach(record, causation_id, evidence);
        }

        let ProviderAttachment {
            attempt_id: producer_attempt_id,
            stream,
        } = match self
            .provider
            .attach(id, attempt_id, record.durable_launch.as_ref(), token)
        {
            Ok(attachment) => attachment,
            Err(error) => return self.abort_attach(record, causation_id, provider_evidence(error)),
        };
        if producer_attempt_id != record.attempt_id {
            return self.abort_attach(
                record,
                causation_id,
                "provider attachment acknowledgement did not match the durable attempt".into(),
            );
        }
        if record.phase == SessionPhase::Booting {
            record.phase = SessionPhase::GuestReady;
            if let Err(error) = self.store.save(record.clone()) {
                return store_failure(causation_id, error);
            }
        }
        if let Err(evidence) = self.deliver_pending_bootstrap(&mut record) {
            return self.abort_attach(record, causation_id, evidence);
        }
        record.phase = SessionPhase::Attaching;
        if let Err(error) = self.store.save(record.clone()) {
            return self.abort_attach(record, causation_id, error.0);
        }
        record.phase = SessionPhase::Attached;
        if let Err(error) = self.store.save(record.clone()) {
            return self.abort_attach(record, causation_id, error.0);
        }
        record.phase = SessionPhase::Running;
        if let Err(error) = self.store.save(record.clone()) {
            return self.abort_attach(record, causation_id, error.0);
        }
        OperationResult::success(AttachedSession { record, stream }, causation_id)
    }

    /// Stops and idempotently destroys a running session, returning its capacity slot.
    pub fn stop_and_destroy(
        &self,
        id: &SessionId,
        causation_id: impl Into<String>,
    ) -> OperationResult<SessionRecord> {
        let causation_id = causation_id.into();
        let Ok(_lifecycle_guard) = self.lifecycle_lock.lock() else {
            return OperationResult::failure(
                FailureClass::TransientInfrastructure,
                causation_id,
                "lifecycle lock is unavailable",
            );
        };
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
        if matches!(
            record.phase,
            SessionPhase::Destroyed | SessionPhase::Failed | SessionPhase::Evicted
        ) {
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
            if let Err(error) = self.cleanup_provider_resource(&mut record) {
                return provider_failure(causation_id, error);
            }
        }
        record.phase = SessionPhase::Destroyed;
        match self.store.save(record.clone()) {
            Ok(()) => {
                self.discard_initial_credentials(id);
                OperationResult::success(record, causation_id)
            }
            Err(error) => store_failure(causation_id, error),
        }
    }

    /// Marks durable active records failed when provider reality lacks their resource.
    ///
    /// # Errors
    ///
    /// Returns an error when provider reality or durable records cannot be read or updated.
    pub fn reconcile(&self) -> Result<Vec<SessionId>, StoreError> {
        let _lifecycle_guard = self
            .lifecycle_lock
            .lock()
            .map_err(|_| StoreError("lifecycle lock is unavailable".into()))?;
        let provider_ids: BTreeSet<_> = self
            .provider
            .list()
            .map_err(provider_store_error)?
            .into_iter()
            .map(|session| session.id)
            .collect();
        let mut changed = Vec::new();
        for mut record in self.store.all()? {
            if provider_ids.contains(&record.id)
                && matches!(record.phase, SessionPhase::Booting | SessionPhase::Running)
                && record.durable_launch.is_some()
            {
                let relay_is_healthy = self
                    .provider
                    .inspect_relay(&record.id)
                    .is_ok_and(|inspection| relay_inspection_matches(&record, &inspection));
                if relay_is_healthy {
                    if let Some(launch) = record.durable_launch.as_mut() {
                        if launch.status == DurableLaunchStatus::Starting {
                            launch.status = DurableLaunchStatus::Ready;
                            self.store.save(record.clone())?;
                            changed.push(record.id);
                        }
                    }
                    continue;
                }
                // A declared workload may be retained after restart only if the fixed relay proves
                // its exact immutable identity and a stream-safe state. VM existence alone cannot
                // prove that the original child survived, so compensate instead of relaunching.
                record.phase = SessionPhase::Stopping;
                self.store.save(record.clone())?;
                self.cleanup_provider_resource(&mut record)
                    .map_err(provider_store_error)?;
                record.phase = SessionPhase::Destroyed;
                self.store.save(record.clone())?;
                self.discard_initial_credentials(&record.id);
                changed.push(record.id);
                continue;
            }
            if matches!(
                record.phase,
                SessionPhase::Accepted
                    | SessionPhase::Provisioning
                    | SessionPhase::GuestReady
                    | SessionPhase::Attaching
                    | SessionPhase::Attached
                    | SessionPhase::Draining
                    | SessionPhase::Relocating
                    | SessionPhase::Stopping
            ) && provider_ids.contains(&record.id)
            {
                // A provider resource reported for Accepted is an impossible partial side
                // effect; the other listed phases cannot recover their attach stream, one-shot
                // bootstrap payload, or drain/relocation context. Converge by compensation
                // instead of leaving a capacity-consuming record that no caller can safely
                // resume.
                record.phase = SessionPhase::Stopping;
                self.store.save(record.clone())?;
                self.cleanup_provider_resource(&mut record)
                    .map_err(provider_store_error)?;
                record.phase = SessionPhase::Destroyed;
                self.store.save(record.clone())?;
                self.discard_initial_credentials(&record.id);
                changed.push(record.id);
            } else if record.phase == SessionPhase::Stopping && !provider_ids.contains(&record.id) {
                // A crash may occur after provider deletion but before the final durable save.
                // Provider absence proves cleanup completion, including the private guest target
                // that disappears with its resource, so retain a successful terminal result.
                if let Some(bootstrap) = record.bootstrap.as_mut() {
                    bootstrap.delivery_status = BootstrapDeliveryStatus::Removed;
                }
                record.phase = SessionPhase::Destroyed;
                self.store.save(record.clone())?;
                self.discard_initial_credentials(&record.id);
                changed.push(record.id);
            } else if record.phase.consumes_capacity() && !provider_ids.contains(&record.id) {
                record.phase = SessionPhase::Failed;
                self.store.save(record.clone())?;
                self.discard_initial_credentials(&record.id);
                changed.push(record.id);
            }
        }
        Ok(changed)
    }

    fn find(&self, id: &SessionId) -> Result<SessionRecord, StoreError> {
        self.store
            .get(id)?
            .ok_or_else(|| StoreError("session does not exist".into()))
    }

    fn cache_initial_credentials(
        &self,
        id: &SessionId,
        attach_token: AttachToken,
        bootstrap: Option<BootstrapSecret>,
    ) -> Result<(), StoreError> {
        self.attach_token_cache
            .lock()
            .map_err(|_| StoreError("attach credential cache lock poisoned".into()))?
            .insert(id.clone(), attach_token);
        if let Some(bootstrap) = bootstrap {
            self.bootstrap_secret_cache
                .lock()
                .map_err(|_| StoreError("bootstrap secret cache lock poisoned".into()))?
                .insert(id.clone(), bootstrap);
        }
        Ok(())
    }

    fn discard_initial_credentials(&self, id: &SessionId) {
        if let Ok(mut tokens) = self.attach_token_cache.lock() {
            tokens.remove(id);
        }
        if let Ok(mut secrets) = self.bootstrap_secret_cache.lock() {
            secrets.remove(id);
        }
    }

    fn ensure_bootstrap_is_attachable(&self, record: &SessionRecord) -> Result<(), String> {
        let Some(metadata) = record.bootstrap.as_ref() else {
            return Ok(());
        };
        if metadata.delivery_status != BootstrapDeliveryStatus::Pending {
            return Ok(());
        }
        if metadata.is_expired_at(now_epoch_millis()) {
            return Err("bootstrap payload expired before private delivery".into());
        }
        Self::validate_bootstrap_target(record)?;
        self.bootstrap_secret_cache
            .lock()
            .map_err(|_| "bootstrap secret cache lock poisoned".to_owned())?
            .contains_key(&record.id)
            .then_some(())
            .ok_or_else(|| {
                "bootstrap payload is unavailable after daemon restart; refusing attachment".into()
            })
    }

    fn deliver_pending_bootstrap(&self, record: &mut SessionRecord) -> Result<(), String> {
        let Some(metadata) = record.bootstrap.clone() else {
            return Ok(());
        };
        if metadata.delivery_status != BootstrapDeliveryStatus::Pending {
            return Ok(());
        }
        let secret = self
            .bootstrap_secret_cache
            .lock()
            .map_err(|_| "bootstrap secret cache lock poisoned".to_owned())?
            .remove(&record.id)
            .ok_or_else(|| "bootstrap payload is unavailable for private delivery".to_owned())?;
        if secret.metadata() != metadata || secret.is_expired_at(now_epoch_millis()) {
            return Err("bootstrap payload failed an in-memory delivery check".into());
        }
        Self::validate_bootstrap_target(record)?;
        let acknowledgement = self
            .provider
            .deliver_bootstrap(&record.id, &secret)
            .map_err(provider_evidence)?;
        if acknowledgement.id != metadata.id || acknowledgement.guest_path != metadata.guest_path {
            return Err("provider bootstrap acknowledgement did not match durable metadata".into());
        }
        let Some(metadata) = record.bootstrap.as_mut() else {
            return Err("bootstrap metadata disappeared during delivery".into());
        };
        metadata.delivery_status = BootstrapDeliveryStatus::Delivered;
        self.store.save(record.clone()).map_err(|error| error.0)
    }

    fn validate_bootstrap_target(record: &SessionRecord) -> Result<(), String> {
        let Some(metadata) = record.bootstrap.as_ref() else {
            return Ok(());
        };
        let guest_cwd = record.guest_cwd.as_ref().ok_or_else(|| {
            "provider did not return an authoritative guest working directory".to_owned()
        })?;
        let guest_workspace = AbsoluteGuestPath::parse(guest_cwd.clone())
            .map_err(|_| "provider returned an unsafe guest working directory".to_owned())?;
        if metadata.guest_path.is_at_or_below(&guest_workspace) {
            return Err("bootstrap target overlaps the provider guest workspace".into());
        }
        Ok(())
    }

    fn workspace_reader(&self, id: &SessionId) -> Result<WorkspaceReader, WorkspaceAccessError> {
        let record = self
            .store
            .get(id)
            .map_err(|_| WorkspaceAccessError::StoreUnavailable)?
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
        if let Err(error) = self.cleanup_provider_resource(&mut record) {
            return provider_failure(causation_id, error);
        }
        record.phase = SessionPhase::Destroyed;
        let id = record.id.clone();
        match self.store.save(record) {
            Ok(()) => {
                self.discard_initial_credentials(&id);
                store_failure(causation_id, persistence_error)
            }
            Err(error) => store_failure(causation_id, error),
        }
    }

    fn abort_attach(
        &self,
        mut record: SessionRecord,
        causation_id: String,
        evidence: String,
    ) -> OperationResult<AttachedSession> {
        record.phase = SessionPhase::Stopping;
        let _ = self.store.save(record.clone());
        if let Err(error) = self.cleanup_provider_resource(&mut record) {
            return provider_failure(causation_id, error);
        }
        record.phase = SessionPhase::Destroyed;
        let id = record.id.clone();
        if let Err(error) = self.store.save(record) {
            return store_failure(causation_id, error);
        }
        self.discard_initial_credentials(&id);
        OperationResult::failure(
            FailureClass::TransientInfrastructure,
            causation_id,
            evidence,
        )
    }

    fn compensate_after_create_error(
        &self,
        mut record: SessionRecord,
        causation_id: String,
        create_error: ProviderError,
    ) -> OperationResult<SessionRecord> {
        record.phase = SessionPhase::Stopping;
        let _ = self.store.save(record.clone());
        if let Err(error) = self.cleanup_provider_resource(&mut record) {
            return provider_failure(causation_id, error);
        }
        record.phase = SessionPhase::Destroyed;
        if let Err(error) = self.store.save(record) {
            return store_failure(causation_id, error);
        }
        provider_failure(causation_id, create_error)
    }

    fn cleanup_provider_resource(&self, record: &mut SessionRecord) -> Result<(), ProviderError> {
        if let Some(metadata) = record.bootstrap.as_mut() {
            if metadata.delivery_status != BootstrapDeliveryStatus::Removed {
                match self.provider.remove_bootstrap(&record.id, metadata) {
                    Ok(()) | Err(ProviderError::NotFound) => {
                        metadata.delivery_status = BootstrapDeliveryStatus::Removed;
                        self.store
                            .save(record.clone())
                            .map_err(|error| ProviderError::Unavailable(error.0))?;
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        match self.provider.stop(&record.id) {
            Ok(()) | Err(ProviderError::NotFound) => {}
            Err(error) => return Err(error),
        }
        match self.provider.destroy(&record.id) {
            Ok(()) | Err(ProviderError::NotFound) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

fn relay_inspection_matches(
    record: &SessionRecord,
    inspection: &remuda_core::RelayInspection,
) -> bool {
    let Some(launch) = record.durable_launch.as_ref() else {
        return false;
    };
    launch.status != DurableLaunchStatus::Terminal
        && inspection.session_id == record.id
        && inspection.attempt_id == record.attempt_id
        && inspection.relay_identity == launch.relay_identity
        && matches!(
            inspection.phase,
            remuda_core::GuestRelayPhase::Ready | remuda_core::GuestRelayPhase::Attached
        )
}

fn now_epoch_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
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
