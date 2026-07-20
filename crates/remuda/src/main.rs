//! Command entrypoint for the thin local Remuda client.

mod client;

use remuda_core::SessionId;
use remuda_wire::{LeaseRequest, Request};
use std::path::PathBuf;

fn main() {
    if let Err(error) = run(std::env::args().skip(1).collect()) {
        eprintln!("remuda: {error}");
        std::process::exit(2);
    }
}

fn run(mut arguments: Vec<String>) -> Result<(), String> {
    if arguments
        .first()
        .map(String::as_str)
        .is_some_and(|value| matches!(value, "version" | "--version" | "-V"))
    {
        println!("remuda {}", env!("CARGO_PKG_VERSION"));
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
    let request = match command {
        "doctor" if arguments.len() == 1 => Request::Doctor,
        "ps" if arguments.len() == 1 => Request::Ps,
        "lease" => Request::Lease(LeaseRequest {
            image_digest: required_option(&mut arguments, "--image")?,
            xcode: take_option(&mut arguments, "--xcode").unwrap_or_else(|| "16.4".into()),
            simulator: take_option(&mut arguments, "--simulator")
                .unwrap_or_else(|| "ios-18".into()),
            causation_id: take_option(&mut arguments, "--causation")
                .unwrap_or_else(|| "cli".into()),
        }),
        "stop" if arguments.len() >= 2 => Request::Stop {
            id: SessionId::parse(arguments[1].clone()).map_err(|error| error.to_string())?,
            causation_id: take_option(&mut arguments, "--causation")
                .unwrap_or_else(|| "cli".into()),
        },
        _ => return Err(usage()),
    };
    client::call(&socket, &request)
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
    take_option(arguments, option).ok_or_else(|| format!("missing required {option}"))
}

fn usage() -> String {
    "usage: remuda [--socket PATH] <doctor|ps|lease|stop>; lease requires --image OCI@sha256:…"
        .into()
}
