//! A bounded, dependency-free line protocol for local Remuda clients.
//!
//! One Unix-socket connection carries exactly one request and response. The compact protocol
//! keeps v0.1 inspectable while preserving a clean boundary for a future versioned RPC.

#![forbid(unsafe_code)]

mod error;
mod escape;
mod request;
mod response;

pub use error::WireError;
pub use request::{LeaseRequest, Request, encode_request, parse_request};
pub use response::{Response, encode_response};

/// The largest request accepted by the daemon before parsing.
pub const MAX_FRAME_BYTES: usize = 8 * 1024;
