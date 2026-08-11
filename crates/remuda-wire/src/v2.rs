use remuda_core::{
    AbsoluteGuestPath, AttachToken, AttemptId, BootstrapSecret, CapabilitySet, DoctorCheck,
    SessionId, SessionRecord, SessionSpec, WorkloadSpec, WorkspacePath, WorkspaceRoot,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The supported v2 protocol major version.
pub const V2_PROTOCOL_MAJOR: u16 = 2;
/// The supported v2 protocol minor version.
pub const V2_PROTOCOL_MINOR: u16 = 0;
/// Maximum framed v2 control request payload, excluding its four-byte prefix.
pub const MAX_V2_CONTROL_REQUEST_BYTES: usize = 64 * 1024;
/// Maximum framed v2 control response payload, excluding its four-byte prefix.
pub const MAX_V2_CONTROL_RESPONSE_BYTES: usize = 256 * 1024;
/// Maximum v2 attach-data frame size for the authenticated workload stream.
pub const MAX_V2_ATTACH_FRAME_BYTES: usize = 64 * 1024;
/// Maximum raw workspace bytes returned in one v2 control response.
///
/// The lower layer supports larger bounded reads, but this limit leaves room for base64 and the
/// JSON envelope within [`MAX_V2_CONTROL_RESPONSE_BYTES`].
pub const MAX_V2_WORKSPACE_READ_BYTES: usize = 128 * 1024;
/// Maximum entries returned by a v2 workspace list response.
pub const MAX_V2_WORKSPACE_LIST_ENTRIES: usize = 500;
/// Maximum UTF-8 bytes surfaced in any typed error evidence string.
pub const MAX_V2_EVIDENCE_BYTES: usize = 8 * 1024;
/// Maximum decoded JSON object/array nesting depth for one control message.
pub const MAX_V2_JSON_DEPTH: usize = 32;

/// A version understood by a v2 client or daemon.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProtocolVersion {
    /// Wire-protocol major version.
    pub major: u16,
    /// Wire-protocol minor version.
    pub minor: u16,
}

impl ProtocolVersion {
    /// The one v2 version this daemon currently implements.
    #[must_use]
    pub const fn current() -> Self {
        Self {
            major: V2_PROTOCOL_MAJOR,
            minor: V2_PROTOCOL_MINOR,
        }
    }
}

/// Parsed v2 control request supported by the current implementation slice.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum V2Request {
    /// Reports non-secret daemon and provider diagnostic evidence.
    Doctor(DoctorRequest),
    /// Performs a version and bounds negotiation without a session side effect.
    Hello(HelloRequest),
    /// Starts one immutable attempt through the host-local admission owner.
    StartSession(StartSessionRequest),
    /// Authenticates and upgrades this connection into one workload byte stream.
    AttachSession(AttachSessionRequest),
    /// Idempotently stops and destroys one durable session.
    StopSession(StopSessionRequest),
    /// Lists bounded durable session metadata.
    InspectSessions(InspectSessionsRequest),
    /// Lists descriptor-resolved entries below one durable session's workspace root.
    ListWorkspace(ListWorkspaceRequest),
    /// Returns descriptor-resolved metadata below one durable session's workspace root.
    StatWorkspace(StatWorkspaceRequest),
    /// Reads bounded opaque bytes below one durable session's workspace root.
    ReadWorkspace(ReadWorkspaceRequest),
}

/// A validated Doctor request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DoctorRequest {
    /// Caller-selected request correlation identifier.
    pub request_id: String,
}

/// A validated Hello request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HelloRequest {
    /// Caller-selected request correlation identifier.
    pub request_id: String,
    /// Caller-identifying diagnostic label.
    pub client_name: String,
}

/// A strictly validated v2 control response envelope for independent clients.
#[derive(Clone, Debug, PartialEq)]
pub struct V2Response {
    /// Correlation identifier echoed by the daemon.
    pub request_id: String,
    /// Whether the operation succeeded.
    pub ok: bool,
    /// Operation-specific success data, when `ok` is true.
    pub body: Option<Value>,
    /// Structured typed failure, when `ok` is false.
    pub error: Option<V2ErrorResponse>,
}

/// The successful, closed-schema body returned by v2 Hello negotiation.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct V2HelloResponse {
    /// Version selected by the daemon for this connection.
    pub negotiated_version: ProtocolVersion,
    /// Exact protocol limits selected for this connection.
    pub limits: V2EffectiveLimits,
    /// Ordered public operations supported by this daemon build.
    pub capabilities: Vec<String>,
    /// Non-secret identifier for the daemon build artifact.
    pub build_artifact_digest: String,
}

/// The bounded control and attach limits negotiated during v2 Hello.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct V2EffectiveLimits {
    /// Maximum control request payload bytes, excluding the four-byte prefix.
    pub control_request_bytes: usize,
    /// Maximum control response payload bytes, excluding the four-byte prefix.
    pub control_response_bytes: usize,
    /// Maximum attach data frame payload bytes, excluding the four-byte prefix.
    pub attach_frame_bytes: usize,
    /// Maximum raw workspace bytes returned in one control response.
    pub workspace_read_bytes: usize,
}

/// A non-secret typed v2 operation failure returned in a response envelope.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V2ErrorResponse {
    /// Operation selected by the daemon.
    pub operation: String,
    /// Lifecycle phase in which the failure occurred.
    pub phase: String,
    /// Stable failure class.
    pub class: String,
    /// Whether retry is declared safe by the daemon.
    pub retryable: bool,
    /// Bounded causal correlation identifier.
    pub causation_id: String,
    /// Stable machine-readable error code.
    pub code: String,
    /// Bounded non-secret diagnostic evidence.
    pub evidence: String,
}

/// A validated `StartSession` request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StartSessionRequest {
    /// Caller-selected request correlation identifier.
    pub request_id: String,
    /// Provider-neutral immutable session requirements.
    pub spec: SessionSpec,
}

/// A validated `AttachSession` request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AttachSessionRequest {
    /// Caller-selected request correlation identifier.
    pub request_id: String,
    /// Durable session selected for the authenticated transport upgrade.
    pub session_id: SessionId,
    /// Immutable attempt identity that the producer must acknowledge exactly.
    pub attempt_id: AttemptId,
    /// Opaque 256-bit session credential issued only by `StartSession`.
    pub attach_token: AttachToken,
}

/// A validated `StopSession` request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StopSessionRequest {
    /// Caller-selected request correlation identifier.
    pub request_id: String,
    /// Session selected for idempotent cleanup.
    pub session_id: SessionId,
}

/// A validated `InspectSessions` request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InspectSessionsRequest {
    /// Caller-selected request correlation identifier.
    pub request_id: String,
}

/// A validated `ListWorkspace` request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ListWorkspaceRequest {
    /// Caller-selected request correlation identifier.
    pub request_id: String,
    /// Durable session authority selected for the operation.
    pub session_id: SessionId,
    /// Relative directory path below the selected workspace root.
    pub path: WorkspacePath,
    /// Maximum entries the caller accepts in this response.
    pub maximum_entries: usize,
}

/// A validated `StatWorkspace` request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StatWorkspaceRequest {
    /// Caller-selected request correlation identifier.
    pub request_id: String,
    /// Durable session authority selected for the operation.
    pub session_id: SessionId,
    /// Relative path below the selected workspace root.
    pub path: WorkspacePath,
}

/// A validated `ReadWorkspace` request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReadWorkspaceRequest {
    /// Caller-selected request correlation identifier.
    pub request_id: String,
    /// Durable session authority selected for the operation.
    pub session_id: SessionId,
    /// Relative file path below the selected workspace root.
    pub path: WorkspacePath,
    /// Zero-based byte offset into the descriptor-resolved regular file.
    pub offset: u64,
    /// Maximum raw bytes the caller accepts in this response.
    pub byte_limit: u64,
}

/// A non-secret kind returned from a workspace descriptor operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkspaceObjectKind {
    /// A regular file.
    File,
    /// A directory.
    Directory,
    /// Another safe-to-identify file-system object.
    Other,
}

impl WorkspaceObjectKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Directory => "directory",
            Self::Other => "other",
        }
    }
}

/// One descriptor-resolved entry supplied to a workspace-list response encoder.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkspaceEntryResponse {
    /// UTF-8 base name, never a client-supplied path.
    pub name: String,
    /// Descriptor-observed entry kind.
    pub kind: WorkspaceObjectKind,
    /// Descriptor-observed byte size.
    pub size_bytes: u64,
}

/// A v2 wire error that is safe to expose in a control envelope.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum V2WireError {
    /// The frame prefix declared a payload above the configured bound.
    FrameTooLarge,
    /// A control frame has no payload.
    EmptyFrame,
    /// The peer closed before the frame's declared payload arrived.
    TruncatedFrame,
    /// JSON or one of its strict schemas was invalid.
    MalformedRequest,
    /// A JSON request exceeded the control-message nesting limit.
    NestingTooDeep,
    /// The client and daemon have no compatible protocol version.
    ProtocolIncompatible,
    /// A syntactically valid v2 operation is not implemented by this daemon slice.
    UnsupportedOperation,
    /// A local response unexpectedly exceeded its configured output bound.
    ResponseTooLarge,
    /// JSON serialization unexpectedly failed.
    ResponseEncoding,
}

/// A typed v2 response validation failure for independent clients.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum V2ResponseError {
    /// The frame prefix declared an empty or oversized response payload.
    InvalidFrameLength,
    /// The response JSON or its closed schema was invalid.
    MalformedResponse,
    /// The response does not use the negotiated protocol version.
    ProtocolIncompatible,
    /// The response correlation identifier did not match the caller's request.
    RequestIdMismatch,
}

impl V2ResponseError {
    /// Stable machine-readable response validation failure identifier.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidFrameLength => "invalid_response_frame_length",
            Self::MalformedResponse => "malformed_response",
            Self::ProtocolIncompatible => "protocol_incompatible",
            Self::RequestIdMismatch => "request_id_mismatch",
        }
    }
}

impl V2WireError {
    /// Stable machine-readable error identifier.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::FrameTooLarge => "frame_too_large",
            Self::EmptyFrame => "empty_frame",
            Self::TruncatedFrame => "truncated_frame",
            Self::MalformedRequest => "malformed_request",
            Self::NestingTooDeep => "json_nesting_too_deep",
            Self::ProtocolIncompatible => "protocol_incompatible",
            Self::UnsupportedOperation => "unsupported_operation",
            Self::ResponseTooLarge => "response_too_large",
            Self::ResponseEncoding => "response_encoding",
        }
    }

    /// Bounded, non-secret diagnostic evidence.
    #[must_use]
    pub const fn evidence(self) -> &'static str {
        match self {
            Self::FrameTooLarge => "control frame exceeds the configured request limit",
            Self::EmptyFrame => "control frame must contain one JSON request",
            Self::TruncatedFrame => "control frame ended before its declared length",
            Self::MalformedRequest => "control request does not match the closed v2 schema",
            Self::NestingTooDeep => "control request exceeds the configured JSON nesting limit",
            Self::ProtocolIncompatible => {
                "client and daemon do not share a supported protocol version"
            }
            Self::UnsupportedOperation => "control operation is not implemented by this daemon",
            Self::ResponseTooLarge => "control response exceeds the configured response limit",
            Self::ResponseEncoding => "control response could not be encoded",
        }
    }
}

/// Validates a v2 frame prefix before allocating a request payload.
///
/// # Errors
///
/// Returns a typed error for an empty or oversized frame.
pub fn parse_v2_request_length(prefix: [u8; 4]) -> Result<usize, V2WireError> {
    let length = u32::from_be_bytes(prefix) as usize;
    if length == 0 {
        Err(V2WireError::EmptyFrame)
    } else if length > MAX_V2_CONTROL_REQUEST_BYTES {
        Err(V2WireError::FrameTooLarge)
    } else {
        Ok(length)
    }
}

/// Validates a v2 response frame prefix before allocating a response payload.
///
/// # Errors
///
/// Returns a typed error for an empty or oversized response frame.
pub fn parse_v2_response_length(prefix: [u8; 4]) -> Result<usize, V2ResponseError> {
    let length = u32::from_be_bytes(prefix) as usize;
    if length == 0 || length > MAX_V2_CONTROL_RESPONSE_BYTES {
        Err(V2ResponseError::InvalidFrameLength)
    } else {
        Ok(length)
    }
}

/// Decodes and validates one bounded v2 JSON control request.
///
/// # Errors
///
/// Returns a typed error for malformed JSON, unknown fields, incompatible versions, or
/// operations not implemented by this slice.
pub fn parse_v2_request(payload: &[u8]) -> Result<V2Request, V2WireError> {
    let raw: Value = serde_json::from_slice(payload).map_err(|_| V2WireError::MalformedRequest)?;
    if json_depth(&raw) > MAX_V2_JSON_DEPTH {
        return Err(V2WireError::NestingTooDeep);
    }
    let envelope: RequestEnvelope =
        serde_json::from_value(raw).map_err(|_| V2WireError::MalformedRequest)?;
    if envelope.protocol != ProtocolVersion::current() {
        return Err(V2WireError::ProtocolIncompatible);
    }
    if !valid_identifier(&envelope.request_id, 128) {
        return Err(V2WireError::MalformedRequest);
    }
    let RequestEnvelope {
        request_id,
        operation,
        body,
        ..
    } = envelope;
    match operation.as_str() {
        "Doctor" => parse_doctor_request(request_id, body),
        "Hello" => parse_hello_request(request_id, body),
        "StartSession" => parse_start_session_request(request_id, body),
        "AttachSession" => parse_attach_session_request(request_id, body),
        "StopSession" => parse_stop_session_request(request_id, body),
        "InspectSessions" => parse_inspect_sessions_request(request_id, body),
        "ListWorkspace" => parse_list_workspace_request(request_id, body),
        "StatWorkspace" => parse_stat_workspace_request(request_id, body),
        "ReadWorkspace" => parse_read_workspace_request(request_id, body),
        _ => Err(V2WireError::UnsupportedOperation),
    }
}

/// Decodes and validates one bounded v2 JSON control response.
///
/// # Errors
///
/// Returns a typed error for malformed JSON, closed-schema violations, incompatible versions, or
/// an invalid success/error envelope pairing.
pub fn parse_v2_response(payload: &[u8]) -> Result<V2Response, V2ResponseError> {
    let raw: Value =
        serde_json::from_slice(payload).map_err(|_| V2ResponseError::MalformedResponse)?;
    if json_depth(&raw) > MAX_V2_JSON_DEPTH {
        return Err(V2ResponseError::MalformedResponse);
    }
    let envelope: ParsedResponseEnvelope =
        serde_json::from_value(raw).map_err(|_| V2ResponseError::MalformedResponse)?;
    if envelope.protocol != ProtocolVersion::current() {
        return Err(V2ResponseError::ProtocolIncompatible);
    }
    if !valid_identifier(&envelope.request_id, 128) {
        return Err(V2ResponseError::MalformedResponse);
    }
    let error = envelope.error.map(V2ErrorResponse::try_from).transpose()?;
    if (envelope.ok && error.is_some())
        || (!envelope.ok && (envelope.body.is_some() || error.is_none()))
    {
        return Err(V2ResponseError::MalformedResponse);
    }
    Ok(V2Response {
        request_id: envelope.request_id,
        ok: envelope.ok,
        body: envelope.body,
        error,
    })
}

/// Confirms that a parsed response belongs to one exact caller request.
///
/// # Errors
///
/// Returns a typed mismatch instead of exposing unstructured response text.
pub fn validate_v2_response_request_id(
    response: &V2Response,
    expected_request_id: &str,
) -> Result<(), V2ResponseError> {
    (response.request_id == expected_request_id)
        .then_some(())
        .ok_or(V2ResponseError::RequestIdMismatch)
}

/// Extracts and validates the successful v2 Hello response body.
///
/// # Errors
///
/// Returns a typed malformed-response error unless the response is a successful Hello result with
/// the exact current protocol version, limits, capability inventory, and a bounded build identity.
pub fn parse_v2_hello_response(response: &V2Response) -> Result<V2HelloResponse, V2ResponseError> {
    if !response.ok || response.error.is_some() {
        return Err(V2ResponseError::MalformedResponse);
    }
    let body = response
        .body
        .as_ref()
        .ok_or(V2ResponseError::MalformedResponse)?;
    let hello: V2HelloResponse =
        serde_json::from_value(body.clone()).map_err(|_| V2ResponseError::MalformedResponse)?;
    let exact_limits = V2EffectiveLimits {
        control_request_bytes: MAX_V2_CONTROL_REQUEST_BYTES,
        control_response_bytes: MAX_V2_CONTROL_RESPONSE_BYTES,
        attach_frame_bytes: MAX_V2_ATTACH_FRAME_BYTES,
        workspace_read_bytes: MAX_V2_WORKSPACE_READ_BYTES,
    };
    (hello.negotiated_version == ProtocolVersion::current()
        && hello.limits == exact_limits
        && hello
            .capabilities
            .iter()
            .map(String::as_str)
            .eq(V2_PUBLIC_CAPABILITIES)
        && valid_build_artifact_digest(&hello.build_artifact_digest))
    .then_some(hello)
    .ok_or(V2ResponseError::MalformedResponse)
}

fn parse_doctor_request(request_id: String, body: Value) -> Result<V2Request, V2WireError> {
    let _: EmptyBody = serde_json::from_value(body).map_err(|_| V2WireError::MalformedRequest)?;
    Ok(V2Request::Doctor(DoctorRequest { request_id }))
}

fn parse_hello_request(request_id: String, body: Value) -> Result<V2Request, V2WireError> {
    let body: HelloBody =
        serde_json::from_value(body).map_err(|_| V2WireError::MalformedRequest)?;
    if !valid_identifier(&body.client_name, 128)
        || body.supported_versions.is_empty()
        || body.supported_versions.len() > 16
        || !body
            .supported_versions
            .contains(&ProtocolVersion::current())
    {
        return Err(V2WireError::ProtocolIncompatible);
    }
    Ok(V2Request::Hello(HelloRequest {
        request_id,
        client_name: body.client_name,
    }))
}

fn parse_start_session_request(request_id: String, body: Value) -> Result<V2Request, V2WireError> {
    let body: StartSessionBody =
        serde_json::from_value(body).map_err(|_| V2WireError::MalformedRequest)?;
    let attempt_id =
        AttemptId::parse(body.attempt_id).map_err(|_| V2WireError::MalformedRequest)?;
    if !valid_idempotency_key(&body.idempotency_key)
        || !valid_image_reference(&body.image.reference, &body.image.digest)
        || body.required_capabilities.len() > 32
        || body.required_capabilities.iter().any(|(key, value)| {
            !valid_capability_component(key, 128) || !valid_capability_component(value, 128)
        })
    {
        return Err(V2WireError::MalformedRequest);
    }
    let required_capabilities = body
        .required_capabilities
        .into_iter()
        .fold(CapabilitySet::new(), |capabilities, (key, value)| {
            capabilities.with_fact(key, value)
        });
    let workspace_root = match body.workspace {
        None => None,
        Some(workspace) if workspace.mode == "host_mounted" => Some(
            WorkspaceRoot::parse(workspace.host_root).map_err(|_| V2WireError::MalformedRequest)?,
        ),
        Some(_) => return Err(V2WireError::MalformedRequest),
    };
    let bootstrap = body
        .bootstrap
        .map(|bootstrap| {
            let guest_path = AbsoluteGuestPath::parse(bootstrap.guest_path)
                .map_err(|_| V2WireError::MalformedRequest)?;
            let bytes =
                base64_decode(&bootstrap.bytes).map_err(|()| V2WireError::MalformedRequest)?;
            BootstrapSecret::new(
                bootstrap.id,
                bootstrap.expires_at_epoch_ms,
                guest_path,
                bytes,
            )
            .map_err(|_| V2WireError::MalformedRequest)
        })
        .transpose()?;
    let workload = body
        .workload
        .map(|workload| WorkloadSpec::new(workload.argv).map_err(|_| V2WireError::MalformedRequest))
        .transpose()?;
    let spec = SessionSpec {
        attempt_id,
        idempotency_key: body.idempotency_key,
        image_digest: format!("{}@{}", body.image.reference, body.image.digest),
        required_capabilities,
        workspace_root,
        relocatable: false,
        workload,
        bootstrap,
    };
    spec.validate().map_err(|_| V2WireError::MalformedRequest)?;
    Ok(V2Request::StartSession(StartSessionRequest {
        request_id,
        spec,
    }))
}

fn parse_stop_session_request(request_id: String, body: Value) -> Result<V2Request, V2WireError> {
    let body: StopSessionBody =
        serde_json::from_value(body).map_err(|_| V2WireError::MalformedRequest)?;
    let session_id =
        SessionId::parse(body.session_id).map_err(|_| V2WireError::MalformedRequest)?;
    Ok(V2Request::StopSession(StopSessionRequest {
        request_id,
        session_id,
    }))
}

fn parse_attach_session_request(request_id: String, body: Value) -> Result<V2Request, V2WireError> {
    let body: AttachSessionBody =
        serde_json::from_value(body).map_err(|_| V2WireError::MalformedRequest)?;
    Ok(V2Request::AttachSession(AttachSessionRequest {
        request_id,
        session_id: SessionId::parse(body.session_id).map_err(|_| V2WireError::MalformedRequest)?,
        attempt_id: AttemptId::parse(body.attempt_id).map_err(|_| V2WireError::MalformedRequest)?,
        attach_token: AttachToken::parse(body.attach_token)
            .map_err(|_| V2WireError::MalformedRequest)?,
    }))
}

fn parse_inspect_sessions_request(
    request_id: String,
    body: Value,
) -> Result<V2Request, V2WireError> {
    let _: EmptyBody = serde_json::from_value(body).map_err(|_| V2WireError::MalformedRequest)?;
    Ok(V2Request::InspectSessions(InspectSessionsRequest {
        request_id,
    }))
}

fn parse_list_workspace_request(request_id: String, body: Value) -> Result<V2Request, V2WireError> {
    let body: ListWorkspaceBody =
        serde_json::from_value(body).map_err(|_| V2WireError::MalformedRequest)?;
    let session_id = parse_workspace_session_id(body.session_id)?;
    let path = parse_workspace_path(body.path)?;
    if body.maximum_entries == 0 || body.maximum_entries > MAX_V2_WORKSPACE_LIST_ENTRIES {
        return Err(V2WireError::MalformedRequest);
    }
    Ok(V2Request::ListWorkspace(ListWorkspaceRequest {
        request_id,
        session_id,
        path,
        maximum_entries: body.maximum_entries,
    }))
}

fn parse_stat_workspace_request(request_id: String, body: Value) -> Result<V2Request, V2WireError> {
    let body: StatWorkspaceBody =
        serde_json::from_value(body).map_err(|_| V2WireError::MalformedRequest)?;
    Ok(V2Request::StatWorkspace(StatWorkspaceRequest {
        request_id,
        session_id: parse_workspace_session_id(body.session_id)?,
        path: parse_workspace_path(body.path)?,
    }))
}

fn parse_read_workspace_request(request_id: String, body: Value) -> Result<V2Request, V2WireError> {
    let body: ReadWorkspaceBody =
        serde_json::from_value(body).map_err(|_| V2WireError::MalformedRequest)?;
    if body.byte_limit == 0 || body.byte_limit > MAX_V2_WORKSPACE_READ_BYTES as u64 {
        return Err(V2WireError::MalformedRequest);
    }
    Ok(V2Request::ReadWorkspace(ReadWorkspaceRequest {
        request_id,
        session_id: parse_workspace_session_id(body.session_id)?,
        path: parse_workspace_path(body.path)?,
        offset: body.offset,
        byte_limit: body.byte_limit,
    }))
}

/// Extracts a bounded correlation identifier from an already bounded invalid payload.
#[must_use]
pub fn request_id_hint(payload: &[u8]) -> String {
    string_hint(payload, "request_id", 128)
}

/// Extracts a bounded operation name from an already bounded invalid payload.
#[must_use]
pub fn operation_hint(payload: &[u8]) -> String {
    string_hint(payload, "operation", 128)
}

fn string_hint(payload: &[u8], field: &str, maximum_bytes: usize) -> String {
    serde_json::from_slice::<Value>(payload)
        .ok()
        .and_then(|value| value.get(field)?.as_str().map(ToOwned::to_owned))
        .filter(|value| valid_identifier(value, maximum_bytes))
        .unwrap_or_else(|| "unknown".into())
}

/// Encodes a successful Hello response as one v2 frame.
///
/// # Errors
///
/// Returns a typed error if the response cannot be encoded within the output limit.
pub fn encode_hello_response(request_id: &str) -> Result<Vec<u8>, V2WireError> {
    frame_response(&ResponseEnvelope {
        protocol: ProtocolVersion::current(),
        request_id,
        ok: true,
        body: Some(V2HelloResponse {
            negotiated_version: ProtocolVersion::current(),
            limits: V2EffectiveLimits {
                control_request_bytes: MAX_V2_CONTROL_REQUEST_BYTES,
                control_response_bytes: MAX_V2_CONTROL_RESPONSE_BYTES,
                attach_frame_bytes: MAX_V2_ATTACH_FRAME_BYTES,
                workspace_read_bytes: MAX_V2_WORKSPACE_READ_BYTES,
            },
            capabilities: V2_PUBLIC_CAPABILITIES
                .iter()
                .map(|capability| (*capability).to_owned())
                .collect(),
            build_artifact_digest: option_env!("REMUDA_BUILD_DIGEST")
                .unwrap_or("development-unverified")
                .to_owned(),
        }),
        error: None,
    })
}

/// Encodes a successful Doctor response as one v2 frame.
///
/// # Errors
///
/// Returns a typed error if the response cannot be encoded within the output limit.
pub fn encode_doctor_response(
    request_id: &str,
    checks: &[DoctorCheck],
) -> Result<Vec<u8>, V2WireError> {
    frame_response(&ResponseEnvelope {
        protocol: ProtocolVersion::current(),
        request_id,
        ok: true,
        body: Some(DoctorResponse {
            checks: checks
                .iter()
                .map(|check| DoctorCheckResponse {
                    name: &check.name,
                    passed: check.passed,
                    evidence: bounded_evidence(&check.evidence),
                })
                .collect(),
        }),
        error: None,
    })
}

/// Encodes a successful `StartSession` response as one v2 frame.
///
/// # Errors
///
/// Returns a typed error if the response cannot be encoded within the output limit.
pub fn encode_start_session_response(
    request_id: &str,
    record: &SessionRecord,
    attach_token: Option<&AttachToken>,
) -> Result<Vec<u8>, V2WireError> {
    frame_response(&ResponseEnvelope {
        protocol: ProtocolVersion::current(),
        request_id,
        ok: true,
        body: Some(StartSessionResponse {
            session_id: record.id.as_str(),
            attempt_id: record.attempt_id.as_str(),
            phase: record.phase.as_str(),
            attach_token: attach_token.map(AttachToken::as_str),
        }),
        error: None,
    })
}

/// Encodes a successful `StopSession` response as one v2 frame.
///
/// # Errors
///
/// Returns a typed error if the response cannot be encoded within the output limit.
pub fn encode_stop_session_response(
    request_id: &str,
    record: &SessionRecord,
) -> Result<Vec<u8>, V2WireError> {
    frame_response(&ResponseEnvelope {
        protocol: ProtocolVersion::current(),
        request_id,
        ok: true,
        body: Some(SessionStateResponse {
            session_id: record.id.as_str(),
            attempt_id: record.attempt_id.as_str(),
            phase: record.phase.as_str(),
        }),
        error: None,
    })
}

/// Encodes an acknowledgement that an authenticated `AttachSession` upgrade is now active.
///
/// # Errors
///
/// Returns a typed error if the response cannot be encoded within the output limit.
pub fn encode_attach_session_response(
    request_id: &str,
    record: &SessionRecord,
) -> Result<Vec<u8>, V2WireError> {
    frame_response(&ResponseEnvelope {
        protocol: ProtocolVersion::current(),
        request_id,
        ok: true,
        body: Some(SessionStateResponse {
            session_id: record.id.as_str(),
            attempt_id: record.attempt_id.as_str(),
            phase: record.phase.as_str(),
        }),
        error: None,
    })
}

/// Encodes a successful `InspectSessions` response as one v2 frame.
///
/// # Errors
///
/// Returns a typed error if the response cannot be encoded within the output limit.
pub fn encode_inspect_sessions_response(
    request_id: &str,
    records: &[SessionRecord],
) -> Result<Vec<u8>, V2WireError> {
    frame_response(&ResponseEnvelope {
        protocol: ProtocolVersion::current(),
        request_id,
        ok: true,
        body: Some(InspectSessionsResponse {
            sessions: records
                .iter()
                .map(|record| SessionSummary {
                    session_id: record.id.as_str(),
                    attempt_id: record.attempt_id.as_str(),
                    phase: record.phase.as_str(),
                    provider_resource_id: record.provider_resource_id.as_deref(),
                    bootstrap: record.bootstrap.as_ref().map(|bootstrap| BootstrapSummary {
                        id: &bootstrap.id,
                        expires_at_epoch_ms: bootstrap.expires_at_epoch_ms,
                        guest_path: bootstrap.guest_path.as_str(),
                        delivery_status: bootstrap.delivery_status.as_str(),
                    }),
                })
                .collect(),
        }),
        error: None,
    })
}

/// Encodes a successful `ListWorkspace` response as one v2 frame.
///
/// # Errors
///
/// Returns a typed error if the response cannot be encoded within the output limit.
pub fn encode_list_workspace_response(
    request_id: &str,
    entries: &[WorkspaceEntryResponse],
) -> Result<Vec<u8>, V2WireError> {
    frame_response(&ResponseEnvelope {
        protocol: ProtocolVersion::current(),
        request_id,
        ok: true,
        body: Some(ListWorkspaceResponse {
            workspace_authority: "host_mounted",
            entries: entries
                .iter()
                .map(|entry| WorkspaceEntryEnvelope {
                    name: &entry.name,
                    kind: entry.kind.as_str(),
                    size_bytes: entry.size_bytes,
                })
                .collect(),
        }),
        error: None,
    })
}

/// Encodes a successful `StatWorkspace` response as one v2 frame.
///
/// # Errors
///
/// Returns a typed error if the response cannot be encoded within the output limit.
pub fn encode_stat_workspace_response(
    request_id: &str,
    kind: WorkspaceObjectKind,
    size_bytes: u64,
) -> Result<Vec<u8>, V2WireError> {
    frame_response(&ResponseEnvelope {
        protocol: ProtocolVersion::current(),
        request_id,
        ok: true,
        body: Some(WorkspaceMetadataResponse {
            workspace_authority: "host_mounted",
            kind: kind.as_str(),
            size_bytes,
        }),
        error: None,
    })
}

/// Encodes a successful `ReadWorkspace` response as one v2 frame.
///
/// Raw bytes are base64-encoded only for JSON transport; they are not interpreted as UTF-8.
///
/// # Errors
///
/// Returns a typed error if the response cannot be encoded within the output limit.
pub fn encode_read_workspace_response(
    request_id: &str,
    offset: u64,
    bytes: &[u8],
) -> Result<Vec<u8>, V2WireError> {
    frame_response(&ResponseEnvelope {
        protocol: ProtocolVersion::current(),
        request_id,
        ok: true,
        body: Some(ReadWorkspaceResponse {
            workspace_authority: "host_mounted",
            offset,
            encoding: "base64",
            data: base64_encode(bytes),
        }),
        error: None,
    })
}

/// Encodes a typed v2 error response as one v2 frame.
///
/// # Errors
///
/// Returns a typed error if the response cannot be encoded within the output limit.
pub fn encode_v2_error_response(
    request_id: &str,
    operation: &str,
    error: V2WireError,
) -> Result<Vec<u8>, V2WireError> {
    frame_response(&ResponseEnvelope::<()> {
        protocol: ProtocolVersion::current(),
        request_id,
        ok: false,
        body: None,
        error: Some(ErrorEnvelope {
            operation,
            phase: "wire",
            class: "author_actionable",
            retryable: false,
            causation_id: "wire",
            code: error.code(),
            evidence: error.evidence(),
        }),
    })
}

/// Encodes a typed operation error as one v2 frame.
///
/// # Errors
///
/// Returns a typed error if the response cannot be encoded within the output limit.
pub fn encode_v2_operation_error_response(
    request_id: &str,
    operation: &str,
    class: &str,
    code: &str,
    evidence: &str,
) -> Result<Vec<u8>, V2WireError> {
    frame_response(&ResponseEnvelope::<()> {
        protocol: ProtocolVersion::current(),
        request_id,
        ok: false,
        body: None,
        error: Some(ErrorEnvelope {
            operation,
            phase: "admission",
            class,
            retryable: false,
            causation_id: "wire",
            code,
            evidence: bounded_evidence(evidence),
        }),
    })
}

fn frame_response<T: Serialize>(
    response: &ResponseEnvelope<'_, T>,
) -> Result<Vec<u8>, V2WireError> {
    let payload = serde_json::to_vec(response).map_err(|_| V2WireError::ResponseEncoding)?;
    if payload.len() > MAX_V2_CONTROL_RESPONSE_BYTES {
        return Err(V2WireError::ResponseTooLarge);
    }
    let mut frame = Vec::with_capacity(4 + payload.len());
    let payload_length = u32::try_from(payload.len()).map_err(|_| V2WireError::ResponseTooLarge)?;
    frame.extend_from_slice(&payload_length.to_be_bytes());
    frame.extend_from_slice(&payload);
    Ok(frame)
}

fn valid_identifier(value: &str, maximum_bytes: usize) -> bool {
    !value.is_empty()
        && value.len() <= maximum_bytes
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn bounded_evidence(value: &str) -> &str {
    if value.len() <= MAX_V2_EVIDENCE_BYTES {
        return value;
    }
    let mut boundary = MAX_V2_EVIDENCE_BYTES;
    while !value.is_char_boundary(boundary) {
        boundary -= 1;
    }
    &value[..boundary]
}

fn json_depth(value: &Value) -> usize {
    let mut maximum_depth = 0;
    let mut pending = vec![(value, 1_usize)];
    while let Some((current, depth)) = pending.pop() {
        maximum_depth = maximum_depth.max(depth);
        match current {
            Value::Array(items) => {
                pending.extend(items.iter().map(|item| (item, depth + 1)));
            }
            Value::Object(fields) => {
                pending.extend(fields.values().map(|item| (item, depth + 1)));
            }
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
        }
    }
    maximum_depth
}

fn valid_idempotency_key(value: &str) -> bool {
    !value.is_empty() && value.len() <= 256 && !value.chars().any(char::is_control)
}

fn valid_capability_component(value: &str, maximum_bytes: usize) -> bool {
    !value.is_empty()
        && value.len() <= maximum_bytes
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':' | b'/')
        })
}

fn valid_image_reference(reference: &str, digest: &str) -> bool {
    !reference.is_empty()
        && reference.len() <= 512
        && reference.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':' | b'/')
        })
        && digest.len() == 71
        && digest.starts_with("sha256:")
        && digest[7..]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
}

fn valid_build_artifact_digest(value: &str) -> bool {
    value == "development-unverified"
        || (value.len() == 71
            && value.starts_with("sha256:")
            && value[7..]
                .bytes()
                .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f')))
}

fn parse_workspace_session_id(value: String) -> Result<SessionId, V2WireError> {
    SessionId::parse(value).map_err(|_| V2WireError::MalformedRequest)
}

fn parse_workspace_path(value: String) -> Result<WorkspacePath, V2WireError> {
    WorkspacePath::parse(value).map_err(|_| V2WireError::MalformedRequest)
}

fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0];
        let second = *chunk.get(1).unwrap_or(&0);
        let third = *chunk.get(2).unwrap_or(&0);
        output.push(char::from(ALPHABET[usize::from(first >> 2)]));
        output.push(char::from(
            ALPHABET[usize::from(((first & 0b0000_0011) << 4) | (second >> 4))],
        ));
        output.push(if chunk.len() > 1 {
            char::from(ALPHABET[usize::from(((second & 0b0000_1111) << 2) | (third >> 6))])
        } else {
            '='
        });
        output.push(if chunk.len() > 2 {
            char::from(ALPHABET[usize::from(third & 0b0011_1111)])
        } else {
            '='
        });
    }
    output
}

fn base64_decode(value: &str) -> Result<Vec<u8>, ()> {
    if value.is_empty() || value.len() % 4 != 0 {
        return Err(());
    }
    let mut output = Vec::with_capacity(value.len() / 4 * 3);
    for (chunk_index, chunk) in value.as_bytes().chunks_exact(4).enumerate() {
        let final_chunk = chunk_index + 1 == value.len() / 4;
        let first = base64_value(chunk[0]).ok_or(())?;
        let second = base64_value(chunk[1]).ok_or(())?;
        let third = match chunk[2] {
            b'=' if final_chunk && chunk[3] == b'=' => None,
            byte => Some(base64_value(byte).ok_or(())?),
        };
        let fourth = match chunk[3] {
            b'=' if final_chunk => None,
            byte => Some(base64_value(byte).ok_or(())?),
        };
        if third.is_none() && fourth.is_some() {
            return Err(());
        }
        output.push((first << 2) | (second >> 4));
        if let Some(third) = third {
            output.push(((second & 0b0000_1111) << 4) | (third >> 2));
            if let Some(fourth) = fourth {
                output.push(((third & 0b0000_0011) << 6) | fourth);
            }
        }
    }
    Ok(output)
}

fn base64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestEnvelope {
    protocol: ProtocolVersion,
    request_id: String,
    operation: String,
    body: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ParsedResponseEnvelope {
    protocol: ProtocolVersion,
    request_id: String,
    ok: bool,
    body: Option<Value>,
    #[serde(default)]
    error: Option<ParsedErrorEnvelope>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ParsedErrorEnvelope {
    operation: String,
    phase: String,
    class: String,
    retryable: bool,
    causation_id: String,
    code: String,
    evidence: String,
}

impl TryFrom<ParsedErrorEnvelope> for V2ErrorResponse {
    type Error = V2ResponseError;

    fn try_from(value: ParsedErrorEnvelope) -> Result<Self, Self::Error> {
        if !valid_identifier(&value.operation, 128)
            || !valid_identifier(&value.phase, 128)
            || !valid_identifier(&value.class, 128)
            || !valid_identifier(&value.causation_id, 128)
            || !valid_identifier(&value.code, 128)
            || value.evidence.len() > MAX_V2_EVIDENCE_BYTES
        {
            return Err(V2ResponseError::MalformedResponse);
        }
        Ok(Self {
            operation: value.operation,
            phase: value.phase,
            class: value.class,
            retryable: value.retryable,
            causation_id: value.causation_id,
            code: value.code,
            evidence: value.evidence,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HelloBody {
    client_name: String,
    supported_versions: Vec<ProtocolVersion>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartSessionBody {
    attempt_id: String,
    idempotency_key: String,
    image: ImageBody,
    required_capabilities: std::collections::BTreeMap<String, String>,
    workspace: Option<WorkspaceBody>,
    workload: Option<WorkloadBody>,
    bootstrap: Option<BootstrapBody>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttachSessionBody {
    session_id: String,
    attempt_id: String,
    attach_token: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkspaceBody {
    mode: String,
    host_root: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BootstrapBody {
    id: String,
    expires_at_epoch_ms: u64,
    guest_path: String,
    bytes: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkloadBody {
    argv: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageBody {
    reference: String,
    digest: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StopSessionBody {
    session_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListWorkspaceBody {
    session_id: String,
    path: String,
    maximum_entries: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StatWorkspaceBody {
    session_id: String,
    path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadWorkspaceBody {
    session_id: String,
    path: String,
    offset: u64,
    byte_limit: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyBody {}

#[derive(Serialize)]
struct ResponseEnvelope<'a, T> {
    protocol: ProtocolVersion,
    request_id: &'a str,
    ok: bool,
    body: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<ErrorEnvelope<'a>>,
}

#[derive(Serialize)]
struct DoctorResponse<'a> {
    checks: Vec<DoctorCheckResponse<'a>>,
}

#[derive(Serialize)]
struct DoctorCheckResponse<'a> {
    name: &'a str,
    passed: bool,
    evidence: &'a str,
}

#[derive(Serialize)]
struct StartSessionResponse<'a> {
    session_id: &'a str,
    attempt_id: &'a str,
    phase: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    attach_token: Option<&'a str>,
}

#[derive(Serialize)]
struct SessionStateResponse<'a> {
    session_id: &'a str,
    attempt_id: &'a str,
    phase: &'a str,
}

#[derive(Serialize)]
struct InspectSessionsResponse<'a> {
    sessions: Vec<SessionSummary<'a>>,
}

#[derive(Serialize)]
struct ListWorkspaceResponse<'a> {
    workspace_authority: &'static str,
    entries: Vec<WorkspaceEntryEnvelope<'a>>,
}

#[derive(Serialize)]
struct WorkspaceEntryEnvelope<'a> {
    name: &'a str,
    kind: &'static str,
    size_bytes: u64,
}

#[derive(Serialize)]
struct WorkspaceMetadataResponse {
    workspace_authority: &'static str,
    kind: &'static str,
    size_bytes: u64,
}

#[derive(Serialize)]
struct ReadWorkspaceResponse {
    workspace_authority: &'static str,
    offset: u64,
    encoding: &'static str,
    data: String,
}

#[derive(Serialize)]
struct SessionSummary<'a> {
    session_id: &'a str,
    attempt_id: &'a str,
    phase: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    provider_resource_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bootstrap: Option<BootstrapSummary<'a>>,
}

#[derive(Serialize)]
struct BootstrapSummary<'a> {
    id: &'a str,
    expires_at_epoch_ms: u64,
    guest_path: &'a str,
    delivery_status: &'static str,
}

const V2_PUBLIC_CAPABILITIES: [&str; 9] = [
    "Hello",
    "Doctor",
    "StartSession",
    "AttachSession",
    "InspectSessions",
    "StopSession",
    "ListWorkspace",
    "StatWorkspace",
    "ReadWorkspace",
];

#[derive(Serialize)]
struct ErrorEnvelope<'a> {
    operation: &'a str,
    phase: &'a str,
    class: &'a str,
    retryable: bool,
    causation_id: &'a str,
    code: &'a str,
    evidence: &'a str,
}

#[cfg(test)]
mod tests {
    use super::*;
    use remuda_core::SessionPhase;

    fn hello(body: &str) -> String {
        format!(
            r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"req-1","operation":"Hello","body":{body}}}"#
        )
    }

    #[test]
    fn hello_requires_the_current_version_in_both_locations() {
        let request =
            hello(r#"{"client_name":"test","supported_versions":[{"major":2,"minor":0}]}"#);
        assert!(matches!(
            parse_v2_request(request.as_bytes()),
            Ok(V2Request::Hello(_))
        ));

        let incompatible =
            hello(r#"{"client_name":"test","supported_versions":[{"major":1,"minor":0}]}"#);
        assert_eq!(
            parse_v2_request(incompatible.as_bytes()),
            Err(V2WireError::ProtocolIncompatible)
        );
    }

    #[test]
    fn encoded_hello_response_has_a_typed_identity_contract() {
        let frame = encode_hello_response("req-hello").expect("encode Hello response");
        let payload = &frame[4..];
        let response = parse_v2_response(payload).expect("parse Hello response envelope");
        let hello = parse_v2_hello_response(&response).expect("parse Hello identity");
        assert_eq!(hello.negotiated_version, ProtocolVersion::current());
        assert_eq!(
            hello.limits.control_request_bytes,
            MAX_V2_CONTROL_REQUEST_BYTES
        );
        assert!(
            hello
                .capabilities
                .iter()
                .map(String::as_str)
                .eq(V2_PUBLIC_CAPABILITIES)
        );
        assert_eq!(hello.build_artifact_digest, "development-unverified");
    }

    #[test]
    fn hello_identity_rejects_an_empty_success_body() {
        let response = parse_v2_response(
            br#"{"protocol":{"major":2,"minor":0},"request_id":"req-hello","ok":true,"body":{}}"#,
        )
        .expect("generic response envelope parses");
        assert_eq!(
            parse_v2_hello_response(&response),
            Err(V2ResponseError::MalformedResponse)
        );
    }

    #[test]
    fn closed_schema_rejects_unknown_hello_fields() {
        let request = hello(
            r#"{"client_name":"test","supported_versions":[{"major":2,"minor":0}],"unknown":true}"#,
        );
        assert_eq!(
            parse_v2_request(request.as_bytes()),
            Err(V2WireError::MalformedRequest)
        );
    }

    #[test]
    fn attach_session_requires_an_exact_256_bit_credential() {
        let valid_token = "a".repeat(64);
        let request = format!(
            r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"req-attach","operation":"AttachSession","body":{{"session_id":"ses_abcdef12","attempt_id":"att-attach","attach_token":"{valid_token}"}}}}"#
        );
        let Ok(V2Request::AttachSession(attach)) = parse_v2_request(request.as_bytes()) else {
            panic!("valid AttachSession request must parse");
        };
        assert_eq!(attach.attempt_id.as_str(), "att-attach");
        assert_eq!(
            attach.attach_token.verifier(),
            AttachToken::parse(&valid_token).expect("token").verifier()
        );

        let uppercase_token = format!("A{}", &valid_token[1..]);
        let uppercase = request.replace(&valid_token, &uppercase_token);
        assert_eq!(
            parse_v2_request(uppercase.as_bytes()),
            Err(V2WireError::MalformedRequest)
        );
    }

    #[test]
    fn bootstrap_payload_is_bounded_and_redacted_after_wire_parsing() {
        let marker = "seeded-bootstrap-marker";
        let bytes = base64_encode(marker.as_bytes());
        let request = format!(
            r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"req-bootstrap","operation":"StartSession","body":{{"attempt_id":"att-bootstrap","idempotency_key":"idem-bootstrap","image":{{"reference":"ghcr.io/acme/macos","digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}},"required_capabilities":{{}},"bootstrap":{{"id":"bootstrap-reference","expires_at_epoch_ms":1,"guest_path":"/private/remuda/bootstrap","bytes":"{bytes}"}}}}}}"#
        );
        let Ok(V2Request::StartSession(start)) = parse_v2_request(request.as_bytes()) else {
            panic!("bounded bootstrap request must parse");
        };
        let bootstrap = start.spec.bootstrap.expect("bootstrap payload");
        assert_eq!(bootstrap.bytes().as_bytes(), marker.as_bytes());
        assert!(!format!("{bootstrap:?}").contains(marker));

        let oversized = base64_encode(&vec![0; remuda_core::MAX_BOOTSTRAP_SECRET_BYTES + 1]);
        let oversized_request = request.replace(&bytes, &oversized);
        assert_eq!(
            parse_v2_request(oversized_request.as_bytes()),
            Err(V2WireError::MalformedRequest)
        );
    }

    #[test]
    fn only_the_initial_start_response_can_carry_an_attach_credential() {
        let token = AttachToken::from_random_bytes([3; 32]);
        let record = SessionRecord {
            id: SessionId::new(),
            attempt_id: AttemptId::new(),
            idempotency_key: "idem-attach-response".into(),
            request_fingerprint: "attach-response".into(),
            phase: SessionPhase::Booting,
            provider_resource_id: Some("mock-response".into()),
            guest_cwd: Some("/workspace".into()),
            workspace_root: None,
            attach_token_hash: token.verifier(),
            bootstrap: None,
            durable_launch: None,
            causation_id: "test".into(),
        };

        let initial = encode_start_session_response("req-start", &record, Some(&token))
            .expect("encode initial start response");
        let replay = encode_start_session_response("req-replay", &record, None)
            .expect("encode replay start response");
        let stop = encode_stop_session_response("req-stop", &record).expect("encode stop");

        assert!(
            String::from_utf8(initial[4..].to_vec())
                .expect("initial JSON")
                .contains(token.as_str())
        );
        assert!(
            !String::from_utf8(replay[4..].to_vec())
                .expect("replay JSON")
                .contains("attach_token")
        );
        assert!(
            !String::from_utf8(stop[4..].to_vec())
                .expect("stop JSON")
                .contains("attach_token")
        );
    }

    #[test]
    fn frame_limit_is_checked_before_a_payload_allocation() {
        const OVERSIZED_FRAME_LENGTH: u32 = 64 * 1024 + 1;

        assert_eq!(
            parse_v2_request_length(OVERSIZED_FRAME_LENGTH.to_be_bytes()),
            Err(V2WireError::FrameTooLarge)
        );
    }

    #[test]
    fn operation_error_evidence_is_bounded_without_breaking_utf8() {
        let oversized_evidence = format!("{}界", "x".repeat(MAX_V2_EVIDENCE_BYTES - 1));
        let frame = encode_v2_operation_error_response(
            "req-evidence",
            "StartSession",
            "author_actionable",
            "operation_failed",
            &oversized_evidence,
        )
        .expect("encode bounded error response");
        let payload = serde_json::from_slice::<Value>(&frame[4..]).expect("decode response");
        let evidence = payload["error"]["evidence"]
            .as_str()
            .expect("error evidence is a string");

        assert_eq!(evidence.len(), MAX_V2_EVIDENCE_BYTES - 1);
        assert!(evidence.is_char_boundary(evidence.len()));
    }

    #[test]
    fn doctor_evidence_uses_the_same_bound() {
        let checks = [DoctorCheck {
            name: "test check".into(),
            passed: false,
            evidence: format!("{}界", "x".repeat(MAX_V2_EVIDENCE_BYTES - 1)),
        }];
        let frame = encode_doctor_response("req-doctor", &checks).expect("encode doctor");
        let payload = serde_json::from_slice::<Value>(&frame[4..]).expect("decode response");
        let evidence = payload["body"]["checks"][0]["evidence"]
            .as_str()
            .expect("doctor evidence is a string");

        assert_eq!(evidence.len(), MAX_V2_EVIDENCE_BYTES - 1);
    }

    #[test]
    fn over_nested_control_json_is_rejected_before_schema_dispatch() {
        let nested_body =
            (0..MAX_V2_JSON_DEPTH).fold("{}".into(), |body, _| format!(r#"{{"layer":{body}}}"#));
        let request = format!(
            r#"{{"protocol":{{"major":2,"minor":0}},"request_id":"req-depth","operation":"Doctor","body":{nested_body}}}"#
        );

        assert_eq!(
            parse_v2_request(request.as_bytes()),
            Err(V2WireError::NestingTooDeep)
        );
    }

    #[test]
    fn start_session_accepts_only_an_explicit_absolute_host_workspace_root() {
        let request = r#"{"protocol":{"major":2,"minor":0},"request_id":"req-workspace","operation":"StartSession","body":{"attempt_id":"att-workspace","idempotency_key":"idem-workspace","image":{"reference":"ghcr.io/acme/macos","digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"required_capabilities":{},"workspace":{"mode":"host_mounted","host_root":"/private/workspace"}}}"#;

        let Ok(V2Request::StartSession(start)) = parse_v2_request(request.as_bytes()) else {
            panic!("valid workspace request must parse");
        };
        assert_eq!(
            start
                .spec
                .workspace_root
                .as_ref()
                .map(WorkspaceRoot::as_str),
            Some("/private/workspace")
        );

        let unsafe_root = request.replace("/private/workspace", "relative/workspace");
        assert_eq!(
            parse_v2_request(unsafe_root.as_bytes()),
            Err(V2WireError::MalformedRequest)
        );
        let unknown_mode = request.replace("host_mounted", "provider_default");
        assert_eq!(
            parse_v2_request(unknown_mode.as_bytes()),
            Err(V2WireError::MalformedRequest)
        );
    }

    #[test]
    fn start_session_validates_and_preserves_declared_workload_arguments() {
        let request = r#"{"protocol":{"major":2,"minor":0},"request_id":"req-workload","operation":"StartSession","body":{"attempt_id":"att-workload","idempotency_key":"idem-workload","image":{"reference":"ghcr.io/acme/macos","digest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"required_capabilities":{},"workload":{"argv":["/usr/local/bin/remuda-fixture","--label=hello world"]}}}"#;
        let Ok(V2Request::StartSession(start)) = parse_v2_request(request.as_bytes()) else {
            panic!("valid workload request must parse");
        };
        let workload = start.spec.workload.expect("declared workload");
        assert_eq!(
            workload.argv(),
            ["/usr/local/bin/remuda-fixture", "--label=hello world"]
        );

        let invalid = request.replace("--label=hello world", r"bad\narg");
        assert_eq!(
            parse_v2_request(invalid.as_bytes()),
            Err(V2WireError::MalformedRequest)
        );
    }

    #[test]
    fn workspace_requests_reject_unsafe_paths_and_oversized_reads() {
        let request = r#"{"protocol":{"major":2,"minor":0},"request_id":"req-read","operation":"ReadWorkspace","body":{"session_id":"ses_workspace_0001","path":"artifacts/output.bin","offset":0,"byte_limit":16}}"#;
        assert!(matches!(
            parse_v2_request(request.as_bytes()),
            Ok(V2Request::ReadWorkspace(_))
        ));

        let traversal = request.replace("artifacts/output.bin", "../outside");
        assert_eq!(
            parse_v2_request(traversal.as_bytes()),
            Err(V2WireError::MalformedRequest)
        );
        let oversized = request.replace("\"byte_limit\":16", "\"byte_limit\":131073");
        assert_eq!(
            parse_v2_request(oversized.as_bytes()),
            Err(V2WireError::MalformedRequest)
        );
    }

    #[test]
    fn workspace_read_response_is_base64_and_framed_within_the_control_limit() {
        let frame = encode_read_workspace_response("req-bytes", 4, b"foo\xff")
            .expect("encode opaque workspace bytes");
        let payload = serde_json::from_slice::<Value>(&frame[4..]).expect("decode response");

        assert_eq!(payload["body"]["encoding"], "base64");
        assert_eq!(payload["body"]["data"], "Zm9v/w==");
        assert!(frame.len() <= MAX_V2_CONTROL_RESPONSE_BYTES + 4);
    }

    #[test]
    fn maximum_workspace_read_still_fits_after_base64_and_json_encoding() {
        let bytes = vec![0xff; MAX_V2_WORKSPACE_READ_BYTES];

        let frame = encode_read_workspace_response("req-max-workspace-read", 0, &bytes)
            .expect("maximum configured workspace read must fit");

        assert!(frame.len() <= MAX_V2_CONTROL_RESPONSE_BYTES + 4);
    }

    #[test]
    fn maximum_workspace_list_with_platform_length_names_fits_the_control_limit() {
        let entries = (0..MAX_V2_WORKSPACE_LIST_ENTRIES)
            .map(|index| WorkspaceEntryResponse {
                name: format!("{index:04}-{}", "x".repeat(250)),
                kind: WorkspaceObjectKind::File,
                size_bytes: 0,
            })
            .collect::<Vec<_>>();

        let frame = encode_list_workspace_response("req-large-workspace-list", &entries)
            .expect("maximum configured workspace list must fit");

        assert!(frame.len() <= MAX_V2_CONTROL_RESPONSE_BYTES + 4);
    }
}
