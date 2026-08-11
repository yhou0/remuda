//! Command entrypoint for the thin local Remuda client.

mod client;

use remuda_core::{AttachToken, AttemptId, SessionId, WorkloadSpec, WorkspacePath, WorkspaceRoot};
use remuda_wire::{LeaseRequest, Request};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

fn main() {
    if let Err(error) = run(std::env::args().skip(1).collect()) {
        eprintln!("remuda: {error}");
        std::process::exit(2);
    }
}

fn run(mut arguments: Vec<String>) -> Result<(), String> {
    if arguments.is_empty() {
        print_help(None);
        return Ok(());
    }
    if matches!(arguments[0].as_str(), "--help" | "-h") {
        print_help(None);
        return Ok(());
    }
    if arguments
        .first()
        .map(String::as_str)
        .is_some_and(|value| matches!(value, "version" | "--version" | "-V"))
    {
        println!("remuda {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if arguments[0] == "help" {
        if arguments.len() > 2 {
            return Err("usage: remuda help [COMMAND]".into());
        }
        print_help(arguments.get(1).map(String::as_str));
        return Ok(());
    }
    if arguments[1..]
        .iter()
        .any(|argument| matches!(argument.as_str(), "--help" | "-h"))
    {
        let command = (!matches!(arguments[0].as_str(), "--socket" | "--help" | "-h"))
            .then(|| arguments[0].as_str());
        print_help(command);
        return Ok(());
    }
    if arguments.len() >= 2 && arguments[0] == "mcp" && arguments[1] == "serve" {
        println!(
            r#"{{"jsonrpc":"2.0","method":"remuda/ready","params":{{"protocol_version":"0.1","status":"local-uds-client"}}}}"#
        );
        return Ok(());
    }

    let socket = take_option(&mut arguments, "--socket")
        .map_or_else(|| PathBuf::from(".remuda/remudad.sock"), PathBuf::from);
    let command = arguments
        .first()
        .map(String::as_str)
        .ok_or("missing command")?;
    match command {
        "hello" if arguments.len() == 1 => client::call_v2_hello(&socket),
        "doctor" if arguments.len() == 1 => {
            client::call_v2(&socket, "cli-doctor", "Doctor", &json!({}))
        }
        "ps" | "inspect" if arguments.len() == 1 => {
            client::call_v2(&socket, "cli-inspect", "InspectSessions", &json!({}))
        }
        "start" => {
            let (request_id, body) = start_body(&mut arguments)?;
            client::call_v2(&socket, &request_id, "StartSession", &body)
        }
        "attach" => attach_command(&socket, &mut arguments),
        "stop" if arguments.len() == 2 => {
            let session_id =
                SessionId::parse(arguments[1].clone()).map_err(|error| error.to_string())?;
            client::call_v2(
                &socket,
                "cli-stop",
                "StopSession",
                &json!({"session_id": session_id.as_str()}),
            )
        }
        "workspace-list" => {
            let body = workspace_list_body(&mut arguments)?;
            client::call_v2(&socket, "cli-workspace-list", "ListWorkspace", &body)
        }
        "workspace-stat" => {
            let body = workspace_stat_body(&arguments)?;
            client::call_v2(&socket, "cli-workspace-stat", "StatWorkspace", &body)
        }
        "workspace-read" => {
            let body = workspace_read_body(&mut arguments)?;
            client::call_v2(&socket, "cli-workspace-read", "ReadWorkspace", &body)
        }
        "lease" => {
            let request = Request::Lease(LeaseRequest {
                image_digest: required_option(&mut arguments, "--image")?,
                xcode: take_option(&mut arguments, "--xcode").unwrap_or_else(|| "16.4".into()),
                simulator: take_option(&mut arguments, "--simulator")
                    .unwrap_or_else(|| "ios-18".into()),
                causation_id: take_option(&mut arguments, "--causation")
                    .unwrap_or_else(|| "cli".into()),
            });
            client::call(&socket, &request)
        }
        _ => Err(usage()),
    }
}

fn take_option(arguments: &mut Vec<String>, option: &str) -> Option<String> {
    let index = arguments.iter().position(|value| value == option)?;
    if index + 1 >= arguments.len() {
        return None;
    }
    arguments.remove(index);
    Some(arguments.remove(index))
}

fn required_option(arguments: &mut Vec<String>, option: &str) -> Result<String, String> {
    take_option(arguments, option).ok_or_else(|| {
        format!("missing required {option}; run `remuda --help` or `remuda help COMMAND` for usage")
    })
}

fn attach_command(socket: &std::path::Path, arguments: &mut Vec<String>) -> Result<(), String> {
    if arguments.len() < 2 {
        return Err(usage());
    }
    let session_id = SessionId::parse(arguments[1].clone()).map_err(|error| error.to_string())?;
    let attempt_id = AttemptId::parse(required_option(arguments, "--attempt-id")?)
        .map_err(|error| error.to_string())?;
    let token_file = required_option(arguments, "--attach-token-file")?;
    let token_contents = fs::read_to_string(&token_file)
        .map_err(|error| format!("cannot read attach token file {token_file}: {error}"))?;
    let attach_token =
        AttachToken::parse(token_contents.trim()).map_err(|error| error.to_string())?;
    let request_id = take_option(arguments, "--request-id").unwrap_or_else(|| "cli-attach".into());
    if arguments.len() != 2 {
        return Err(usage());
    }
    client::attach(
        socket,
        &request_id,
        session_id.as_str(),
        attempt_id.as_str(),
        attach_token.as_str(),
    )
}

fn start_body(arguments: &mut Vec<String>) -> Result<(String, Value), String> {
    let request_id = take_option(arguments, "--request-id").unwrap_or_else(|| "cli-start".into());
    let attempt_id = required_option(arguments, "--attempt-id")?;
    let idempotency_key = required_option(arguments, "--idempotency-key")?;
    let image = required_option(arguments, "--image")?;
    let workspace_root = take_option(arguments, "--workspace-root");
    let (reference, digest) = image
        .rsplit_once('@')
        .filter(|(reference, digest)| !reference.is_empty() && !digest.is_empty())
        .ok_or("start --image must be REFERENCE@sha256:LOWERCASE_64_HEX")?;
    let mut required_capabilities = BTreeMap::new();
    for capability in take_options(arguments, "--capability")? {
        let (key, value) = capability
            .split_once('=')
            .filter(|(key, value)| !key.is_empty() && !value.is_empty())
            .ok_or("--capability must be KEY=VALUE")?;
        if required_capabilities
            .insert(key.to_owned(), value.to_owned())
            .is_some()
        {
            return Err(format!("duplicate capability key {key}"));
        }
    }
    let workload_arguments = take_options(arguments, "--workload-arg")?;
    if arguments.len() != 1 {
        return Err(usage());
    }
    let mut body = json!({
        "attempt_id": attempt_id,
        "idempotency_key": idempotency_key,
        "image": {"reference": reference, "digest": digest},
        "required_capabilities": required_capabilities,
    });
    if let Some(workspace_root) = workspace_root {
        let workspace_root =
            WorkspaceRoot::parse(workspace_root).map_err(|error| error.to_string())?;
        body.as_object_mut()
            .expect("start request body is an object")
            .insert(
                "workspace".into(),
                json!({"mode": "host_mounted", "host_root": workspace_root.as_str()}),
            );
    }
    if !workload_arguments.is_empty() {
        let workload = WorkloadSpec::new(workload_arguments).map_err(|error| error.to_string())?;
        body.as_object_mut()
            .expect("start request body is an object")
            .insert("workload".into(), json!({"argv": workload.argv()}));
    }
    Ok((request_id, body))
}

fn workspace_list_body(arguments: &mut Vec<String>) -> Result<Value, String> {
    let (session_id, path) = workspace_target(arguments)?;
    let maximum_entries = take_option(arguments, "--limit")
        .map(|value| {
            value
                .parse::<usize>()
                .map_err(|_| "--limit must be an integer")
        })
        .transpose()?
        .unwrap_or(100);
    if arguments.len() != 3 {
        return Err(usage());
    }
    Ok(json!({
        "session_id": session_id.as_str(),
        "path": path.as_str(),
        "maximum_entries": maximum_entries,
    }))
}

fn workspace_stat_body(arguments: &[String]) -> Result<Value, String> {
    let (session_id, path) = workspace_target(arguments)?;
    if arguments.len() != 3 {
        return Err(usage());
    }
    Ok(json!({"session_id": session_id.as_str(), "path": path.as_str()}))
}

fn workspace_read_body(arguments: &mut Vec<String>) -> Result<Value, String> {
    let (session_id, path) = workspace_target(arguments)?;
    let offset = take_option(arguments, "--offset")
        .map(|value| {
            value
                .parse::<u64>()
                .map_err(|_| "--offset must be an unsigned integer")
        })
        .transpose()?
        .unwrap_or(0);
    let byte_limit = take_option(arguments, "--byte-limit")
        .map(|value| {
            value
                .parse::<u64>()
                .map_err(|_| "--byte-limit must be an unsigned integer")
        })
        .transpose()?
        .unwrap_or(64 * 1024);
    if arguments.len() != 3 {
        return Err(usage());
    }
    Ok(json!({
        "session_id": session_id.as_str(),
        "path": path.as_str(),
        "offset": offset,
        "byte_limit": byte_limit,
    }))
}

fn workspace_target(arguments: &[String]) -> Result<(SessionId, WorkspacePath), String> {
    if arguments.len() < 3 {
        return Err(usage());
    }
    let session_id = SessionId::parse(arguments[1].clone()).map_err(|error| error.to_string())?;
    let path = WorkspacePath::parse(arguments[2].clone()).map_err(|error| error.to_string())?;
    Ok((session_id, path))
}

fn take_options(arguments: &mut Vec<String>, option: &str) -> Result<Vec<String>, String> {
    let mut values = Vec::new();
    while let Some(index) = arguments.iter().position(|value| value == option) {
        if index + 1 >= arguments.len() {
            return Err(format!("missing value for {option}"));
        }
        arguments.remove(index);
        values.push(arguments.remove(index));
    }
    Ok(values)
}

fn usage() -> String {
    "run `remuda --help` for usage; run `remuda help COMMAND` for command details".into()
}

fn print_help(command: Option<&str>) {
    println!("{}", help_text(command));
}

fn help_text(command: Option<&str>) -> &'static str {
    match command {
        None => TOP_LEVEL_HELP,
        Some("hello") => {
            "Connect to remudad and negotiate the supported v2 protocol.\n\nUsage: remuda [--socket PATH] hello"
        }
        Some("doctor") => {
            "Show bounded, non-secret readiness checks from remudad.\n\nUsage: remuda [--socket PATH] doctor"
        }
        Some("ps" | "inspect") => {
            "Inspect durable sessions and provider evidence.\n\nUsage: remuda [--socket PATH] ps"
        }
        Some("start") => {
            "Admit one immutable workload session.\n\nUsage: remuda [--socket PATH] start --attempt-id ID --idempotency-key KEY --image REFERENCE@sha256:LOWERCASE_64_HEX [--workspace-root ABSOLUTE_PATH] [--capability KEY=VALUE]... [--workload-arg ARG]...\n\nThe image must be digest-pinned. Capabilities are exact matches; there is no silent fallback. Workload arguments are passed without a shell; a physical Tart workload must emit the guest readiness line documented in docs/guest-image-contract-v0.1.md."
        }
        Some("attach") => {
            "Authenticate and bridge opaque workload bytes.\n\nUsage: remuda [--socket PATH] attach SESSION_ID --attempt-id ID --attach-token-file PATH\n\nThe token file is caller-owned and should have owner-only permissions. Remuda does not interpret workload protocol bytes."
        }
        Some("stop") => {
            "Idempotently stop and destroy one session.\n\nUsage: remuda [--socket PATH] stop SESSION_ID"
        }
        Some("workspace-list") => {
            "List entries below a session's declared host workspace.\n\nUsage: remuda [--socket PATH] workspace-list SESSION_ID RELATIVE_PATH [--limit N]"
        }
        Some("workspace-stat") => {
            "Read bounded metadata below a session's declared host workspace.\n\nUsage: remuda [--socket PATH] workspace-stat SESSION_ID RELATIVE_PATH"
        }
        Some("workspace-read") => {
            "Read bounded bytes below a session's declared host workspace.\n\nUsage: remuda [--socket PATH] workspace-read SESSION_ID RELATIVE_PATH [--offset N] [--byte-limit N]"
        }
        Some("lease") => {
            "Use the legacy v1 lease operation. Prefer `start` for the versioned v2 lifecycle.\n\nUsage: remuda [--socket PATH] lease --image DIGEST [--xcode VERSION] [--simulator VERSION] [--causation ID]"
        }
        Some("mcp") => {
            "Experimental readiness-only MCP compatibility entrypoint. It does not execute a Remuda lifecycle yet.\n\nUsage: remuda mcp serve"
        }
        Some("help") => "Show help for Remuda or one command.\n\nUsage: remuda help [COMMAND]",
        Some(_) => "Unknown command. Run `remuda --help` to list supported commands.",
    }
}

const TOP_LEVEL_HELP: &str = r"Remuda — host-local isolated session runtime

Usage:
  remuda [--socket PATH] COMMAND [OPTIONS]
  remuda help [COMMAND]
  remuda --version

Commands:
  hello             Negotiate the daemon protocol and show limits
  doctor            Check non-secret host/provider readiness
  start             Start one digest-pinned workload session
  attach            Attach to a session's opaque workload byte stream
  ps, inspect       Inspect durable sessions
  stop              Stop and destroy a session (safe to retry)
  workspace-list    List the declared host workspace
  workspace-stat    Stat one workspace entry
  workspace-read    Read bounded workspace bytes
  lease             Legacy v1 lease operation
  mcp serve         Experimental readiness-only compatibility entrypoint
  help              Show command help

Global options:
  --socket PATH     Unix socket path (default: .remuda/remudad.sock)
  -h, --help        Show this help or command-specific help
  -V, --version     Show the client version

The client is intentionally thin: scheduling, retry policy, workload protocol, and remote
transport remain with the caller. Start with `remuda help start` and the Mock daemon quickstart
in the repository README.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_names_the_safe_lifecycle_and_global_options() {
        assert!(
            TOP_LEVEL_HELP.contains("start             Start one digest-pinned workload session")
        );
        assert!(
            TOP_LEVEL_HELP.contains("stop              Stop and destroy a session (safe to retry)")
        );
        assert!(TOP_LEVEL_HELP.contains("--socket PATH"));
    }

    #[test]
    fn command_help_explains_the_boundary_without_overclaiming_mcp() {
        assert!(help_text(Some("start")).contains("digest-pinned"));
        assert!(help_text(Some("attach")).contains("does not interpret workload protocol bytes"));
        assert!(help_text(Some("mcp")).contains("does not execute a Remuda lifecycle yet"));
    }

    #[test]
    fn start_body_preserves_immutable_fields_and_repeated_capabilities() {
        let mut arguments = vec![
            "start".into(),
            "--attempt-id".into(),
            "att-cli".into(),
            "--idempotency-key".into(),
            "idem-cli".into(),
            "--image".into(),
            "ghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            "--capability".into(),
            "os=darwin".into(),
            "--capability".into(),
            "xcode=16.4".into(),
        ];

        let (request_id, body) = start_body(&mut arguments).expect("valid start body");

        assert_eq!(request_id, "cli-start");
        assert_eq!(body["attempt_id"], "att-cli");
        assert_eq!(body["idempotency_key"], "idem-cli");
        assert_eq!(body["image"]["reference"], "ghcr.io/example/macos");
        assert_eq!(
            body["image"]["digest"],
            "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        );
        assert_eq!(body["required_capabilities"]["os"], "darwin");
        assert_eq!(body["required_capabilities"]["xcode"], "16.4");
    }

    #[test]
    fn start_body_rejects_duplicate_capability_keys() {
        let mut arguments = vec![
            "start".into(),
            "--attempt-id".into(),
            "att-cli".into(),
            "--idempotency-key".into(),
            "idem-cli".into(),
            "--image".into(),
            "ghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            "--capability".into(),
            "os=darwin".into(),
            "--capability".into(),
            "os=linux".into(),
        ];

        assert_eq!(
            start_body(&mut arguments),
            Err("duplicate capability key os".into())
        );
    }

    #[test]
    fn start_body_includes_an_explicit_host_mounted_workspace_only_when_requested() {
        let mut arguments = vec![
            "start".into(),
            "--attempt-id".into(),
            "att-cli-workspace".into(),
            "--idempotency-key".into(),
            "idem-cli-workspace".into(),
            "--image".into(),
            "ghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            "--workspace-root".into(),
            "/private/workspace".into(),
        ];

        let (_, body) = start_body(&mut arguments).expect("valid workspace start body");

        assert_eq!(body["workspace"]["mode"], "host_mounted");
        assert_eq!(body["workspace"]["host_root"], "/private/workspace");
    }

    #[test]
    fn start_body_preserves_workload_argument_boundaries() {
        let mut arguments = vec![
            "start".into(),
            "--attempt-id".into(),
            "att-cli-workload".into(),
            "--idempotency-key".into(),
            "idem-cli-workload".into(),
            "--image".into(),
            "ghcr.io/example/macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            "--workload-arg".into(),
            "/usr/local/bin/remuda-fixture".into(),
            "--workload-arg".into(),
            "--label=hello world".into(),
        ];

        let (_, body) = start_body(&mut arguments).expect("valid workload start body");

        assert_eq!(
            body["workload"]["argv"],
            serde_json::json!(["/usr/local/bin/remuda-fixture", "--label=hello world"])
        );
    }

    #[test]
    fn workspace_read_body_rejects_traversal_before_the_wire() {
        let mut arguments = vec![
            "workspace-read".into(),
            "ses_cli_workspace_0001".into(),
            "../outside".into(),
        ];

        assert_eq!(
            workspace_read_body(&mut arguments),
            Err("invalid relative workspace path".into())
        );
    }
}
