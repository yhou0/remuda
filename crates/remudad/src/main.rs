//! Command entrypoint for the host-local daemon.

use remuda_core::Provider;
use remudad::{Daemon, FileSessionStore, MockProvider, TartConfig, TartProvider, serve};
use std::path::PathBuf;
use std::sync::Arc;

fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    if let Err(error) = run(&arguments) {
        eprintln!("remudad: {error}");
        std::process::exit(2);
    }
}

fn run(arguments: &[String]) -> Result<(), String> {
    let command = arguments.first().map_or("help", String::as_str);
    let options = Options::parse(&arguments[1..])?;
    match command {
        "doctor" => { match options.provider { ProviderKind::Mock => print_doctor(&MockProvider::default()), ProviderKind::Tart => print_doctor(&TartProvider::new(options.tart_config())) }; Ok(()) }
        "serve" => serve_provider(options),
        _ => Err("usage: remudad <doctor|serve> [--provider mock|tart] [--state-dir PATH] [--socket PATH] [--max-sessions N]".into()),
    }
}

fn print_doctor(provider: &impl Provider) {
    for check in provider.doctor() {
        println!(
            "{}: {} — {}",
            check.name,
            if check.passed { "ok" } else { "failed" },
            check.evidence
        );
    }
}

fn serve_provider(options: Options) -> Result<(), String> {
    let store = FileSessionStore::open(&options.state_dir).map_err(|error| error.to_string())?;
    match options.provider {
        ProviderKind::Mock => serve_daemon(MockProvider::default(), store, options),
        ProviderKind::Tart => {
            serve_daemon(TartProvider::new(options.tart_config()), store, options)
        }
    }
}

fn serve_daemon(
    provider: impl Provider + 'static,
    store: FileSessionStore,
    options: Options,
) -> Result<(), String> {
    let provider_name = provider.name().to_owned();
    let daemon = Arc::new(Daemon::new(provider, store, options.max_sessions));
    let repaired = daemon.reconcile().map_err(|error| error.to_string())?;
    if !repaired.is_empty() {
        eprintln!("reconciled {} stale session record(s)", repaired.len());
    }
    eprintln!(
        "remudad {provider_name} provider listening on {}",
        options.socket.display()
    );
    serve(&daemon, options.socket).map_err(|error| error.to_string())
}

struct Options {
    state_dir: PathBuf,
    socket: PathBuf,
    max_sessions: usize,
    provider: ProviderKind,
    xcode: String,
    simulator: String,
    guest_cwd: String,
    tart_binary: PathBuf,
}

#[derive(Clone, Copy)]
enum ProviderKind {
    Mock,
    Tart,
}

impl Options {
    fn parse(arguments: &[String]) -> Result<Self, String> {
        let mut state_dir = PathBuf::from(".remuda");
        let mut socket = None;
        let mut max_sessions = 2;
        let mut provider = ProviderKind::Mock;
        let mut xcode = String::from("16.4");
        let mut simulator = String::from("ios-18");
        let mut guest_cwd = String::from("/Users/admin/remuda");
        let mut tart_binary = PathBuf::from("tart");
        let mut index = 0;
        while index < arguments.len() {
            let value = arguments
                .get(index + 1)
                .ok_or_else(|| format!("missing value for {}", arguments[index]))?;
            match arguments[index].as_str() {
                "--state-dir" => state_dir = PathBuf::from(value),
                "--socket" => socket = Some(PathBuf::from(value)),
                "--max-sessions" => {
                    max_sessions = value
                        .parse()
                        .map_err(|_| "--max-sessions must be a positive integer")?;
                }
                "--provider" => {
                    provider = match value.as_str() {
                        "mock" => ProviderKind::Mock,
                        "tart" => ProviderKind::Tart,
                        _ => return Err("--provider must be mock or tart".into()),
                    }
                }
                "--xcode" => xcode.clone_from(value),
                "--simulator" => simulator.clone_from(value),
                "--guest-cwd" => guest_cwd.clone_from(value),
                "--tart-bin" => tart_binary = PathBuf::from(value),
                option => return Err(format!("unknown option {option}")),
            }
            index += 2;
        }
        if max_sessions == 0 {
            return Err("--max-sessions must be greater than zero".into());
        }
        let socket = socket.unwrap_or_else(|| state_dir.join("remudad.sock"));
        Ok(Self {
            state_dir,
            socket,
            max_sessions,
            provider,
            xcode,
            simulator,
            guest_cwd,
            tart_binary,
        })
    }

    fn tart_config(&self) -> TartConfig {
        TartConfig {
            binary: self.tart_binary.clone(),
            xcode: self.xcode.clone(),
            simulator: self.simulator.clone(),
            guest_cwd: self.guest_cwd.clone(),
        }
    }
}
