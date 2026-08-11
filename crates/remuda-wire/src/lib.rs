//! Bounded local wire protocols for Remuda clients.
//!
//! The v0.1 tab-delimited protocol remains available for compatibility. The v2 protocol uses
//! strict, length-prefixed JSON control frames and begins with Hello negotiation.

#![forbid(unsafe_code)]

mod error;
mod escape;
mod request;
mod response;
mod v2;

pub use error::WireError;
pub use request::{LeaseRequest, Request, encode_request, parse_request};
pub use response::{Response, encode_response};
pub use v2::{
    AttachSessionRequest, DoctorRequest, InspectSessionsRequest, ListWorkspaceRequest,
    MAX_V2_ATTACH_FRAME_BYTES, MAX_V2_CONTROL_REQUEST_BYTES, MAX_V2_CONTROL_RESPONSE_BYTES,
    MAX_V2_EVIDENCE_BYTES, MAX_V2_JSON_DEPTH, MAX_V2_WORKSPACE_LIST_ENTRIES,
    MAX_V2_WORKSPACE_READ_BYTES, ProtocolVersion, ReadWorkspaceRequest, StartSessionRequest,
    StatWorkspaceRequest, StopSessionRequest, V2_PROTOCOL_MAJOR, V2_PROTOCOL_MINOR,
    V2EffectiveLimits, V2ErrorResponse, V2HelloResponse, V2Request, V2Response, V2ResponseError,
    V2WireError, WorkspaceEntryResponse, WorkspaceObjectKind, encode_attach_session_response,
    encode_doctor_response, encode_hello_response, encode_inspect_sessions_response,
    encode_list_workspace_response, encode_read_workspace_response, encode_start_session_response,
    encode_stat_workspace_response, encode_stop_session_response, encode_v2_error_response,
    encode_v2_operation_error_response, operation_hint, parse_v2_hello_response, parse_v2_request,
    parse_v2_request_length, parse_v2_response, parse_v2_response_length, request_id_hint,
    validate_v2_response_request_id,
};

/// The largest request accepted by the daemon before parsing.
pub const MAX_FRAME_BYTES: usize = 8 * 1024;
