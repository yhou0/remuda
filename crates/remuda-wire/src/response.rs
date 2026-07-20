use crate::escape::escape_field;
use remuda_core::{DoctorCheck, FailureClass, OperationResult, SessionRecord};

/// A daemon reply encoded without a JSON or RPC runtime dependency.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Response {
    /// Doctor result.
    Doctor(Vec<DoctorCheck>),
    /// Durable session listing.
    Sessions(Vec<SessionRecord>),
    /// Result from lease admission and provider creation.
    Lease(OperationResult<SessionRecord>),
    /// Result from stop and destruction.
    Stop(OperationResult<SessionRecord>),
    /// A command-level error without a more specific successful response shape.
    Operation(OperationResult<SessionRecord>),
}

/// Encodes a response. Each line begins with `OK` or `ERR`; the final line is `END`.
#[must_use]
pub fn encode_response(response: &Response) -> String {
    let mut lines = match response {
        Response::Doctor(checks) => checks.iter().map(encode_check).collect(),
        Response::Sessions(records) => records.iter().map(encode_session).collect(),
        Response::Lease(result) | Response::Stop(result) | Response::Operation(result) => {
            vec![encode_operation(result)]
        }
    };
    if lines.is_empty() {
        lines.push("OK\tEMPTY".into());
    }
    lines.push("END".into());
    lines.join("\n")
}

fn encode_check(check: &DoctorCheck) -> String {
    format!(
        "OK\tDOCTOR\t{}\t{}\t{}",
        escape_field(&check.name),
        check.passed,
        escape_field(&check.evidence)
    )
}

fn encode_session(record: &SessionRecord) -> String {
    format!(
        "OK\tSESSION\t{}\t{}\t{}\t{}\t{}",
        record.id,
        record.phase.as_str(),
        escape_option(record.provider_resource_id.as_ref()),
        escape_option(record.guest_cwd.as_ref()),
        escape_field(&record.causation_id)
    )
}

fn encode_operation(result: &OperationResult<SessionRecord>) -> String {
    match (&result.value, result.failure) {
        (Some(record), None) => encode_session(record),
        (None, Some(class)) => format!(
            "ERR\t{}\t{}\t{}",
            failure_name(class),
            escape_field(&result.causation_id),
            escape_field(&result.evidence)
        ),
        _ => "ERR\ttransient-infrastructure\tunknown\tinconsistent operation result".into(),
    }
}

fn escape_option(value: Option<&String>) -> String {
    value.map_or_else(|| "-".into(), |item| escape_field(item))
}

fn failure_name(class: FailureClass) -> &'static str {
    match class {
        FailureClass::AuthorActionable => "author-actionable",
        FailureClass::TransientInfrastructure => "transient-infrastructure",
        FailureClass::CapabilityUnsatisfiable => "capability-unsatisfiable",
        FailureClass::CapacityBusy => "capacity-busy",
    }
}
