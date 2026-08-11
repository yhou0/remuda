use crate::{MAX_FRAME_BYTES, WireError, escape::escape_field, escape::unescape_field};
use remuda_core::{AttemptId, CapabilitySet, Durability, Isolation, SessionId, SessionSpec};

/// A client command accepted by a v0.1 daemon.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Request {
    /// Report provider readiness checks.
    Doctor,
    /// List durable session records.
    Ps,
    /// Ask the host-local admission owner to create a macOS session.
    Lease(LeaseRequest),
    /// Gracefully stop and destroy one session.
    Stop { id: SessionId, causation_id: String },
}

/// A constrained macOS lease request safe to carry over the local wire protocol.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LeaseRequest {
    /// Immutable OCI image reference.
    pub image_digest: String,
    /// Exact Xcode release capability.
    pub xcode: String,
    /// Exact simulator runtime capability.
    pub simulator: String,
    /// Opaque caller correlation key.
    pub causation_id: String,
}

impl LeaseRequest {
    /// Converts this constrained wire request to a provider-neutral domain request.
    #[must_use]
    pub fn session_spec(&self) -> SessionSpec {
        let attempt_id = AttemptId::new();
        SessionSpec {
            idempotency_key: format!("v1.{}", attempt_id.as_str()),
            attempt_id,
            image_digest: self.image_digest.clone(),
            required_capabilities: CapabilitySet::new()
                .with_fact("os", "darwin")
                .with_fact("xcode", self.xcode.clone())
                .with_fact("simulator", self.simulator.clone())
                .with_isolation(Isolation::Vm)
                .with_durability(Durability::Durable),
            workspace_root: None,
            relocatable: false,
            workload: None,
            bootstrap: None,
        }
    }
}

/// Parses a single request line.
///
/// # Errors
///
/// Returns a protocol error for malformed, oversized, or unsafe input.
pub fn parse_request(line: &str) -> Result<Request, WireError> {
    if line.len() > MAX_FRAME_BYTES || line.contains('\n') || line.contains('\r') {
        return Err(WireError::Malformed(
            "request frame is too large or contains a line break",
        ));
    }
    let fields: Vec<_> = line.split('\t').collect();
    match fields.as_slice() {
        ["DOCTOR"] => Ok(Request::Doctor),
        ["PS"] => Ok(Request::Ps),
        ["LEASE", image_digest, xcode, simulator, causation_id] => {
            Ok(Request::Lease(LeaseRequest {
                image_digest: unescape_field(image_digest)?,
                xcode: unescape_field(xcode)?,
                simulator: unescape_field(simulator)?,
                causation_id: unescape_field(causation_id)?,
            }))
        }
        ["STOP", session_id, causation_id] => Ok(Request::Stop {
            id: SessionId::parse(unescape_field(session_id)?)
                .map_err(|_| WireError::Malformed("invalid session ID"))?,
            causation_id: unescape_field(causation_id)?,
        }),
        _ => Err(WireError::Malformed("unknown request shape")),
    }
}

/// Encodes a client request as one line, excluding the trailing newline.
#[must_use]
pub fn encode_request(request: &Request) -> String {
    match request {
        Request::Doctor => "DOCTOR".into(),
        Request::Ps => "PS".into(),
        Request::Lease(request) => format!(
            "LEASE\t{}\t{}\t{}\t{}",
            escape_field(&request.image_digest),
            escape_field(&request.xcode),
            escape_field(&request.simulator),
            escape_field(&request.causation_id)
        ),
        Request::Stop { id, causation_id } => {
            format!("STOP\t{}\t{}", id.as_str(), escape_field(causation_id))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lease_round_trips_with_untrusted_field_characters() {
        let request = Request::Lease(LeaseRequest {
            image_digest: "ghcr.io/acme/mac@sha256:abc".into(),
            xcode: "16.4".into(),
            simulator: "ios-18\tbeta".into(),
            causation_id: "ticket\n42".into(),
        });
        assert_eq!(parse_request(&encode_request(&request)), Ok(request));
    }
}
