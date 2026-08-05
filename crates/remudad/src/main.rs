//! Command entrypoint for the host-local daemon.

use remuda_core::Provider;
use remudad::{Daemon, FileSessionStore, MockProvider, TartConfig, TartProvider, serve};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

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
        "doctor" => {
            match options.provider {
                ProviderKind::Mock => print_doctor(&MockProvider::default()),
                ProviderKind::Tart => {
                    let provider = TartProvider::new(options.tart_config())
                        .map_err(|error| format!("invalid Tart configuration: {error:?}"))?;
                    print_doctor(&provider);
                }
            }
            Ok(())
        }
        "serve" => serve_provider(options),
        _ => Err("usage: remudad <doctor|serve> [--provider mock|tart] [--state-dir PATH] [--socket PATH] [--max-sessions N] [--attach-idle-timeout-ms N] [--tart-command-timeout-ms N] [--tart-output-limit-bytes N]".into()),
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
            let provider = TartProvider::new(options.tart_config())
                .map_err(|error| format!("invalid Tart configuration: {error:?}"))?;
            serve_daemon(provider, store, options)
        }
    }
}

fn serve_daemon(
    provider: impl Provider + 'static,
    store: FileSessionStore,
    options: Options,
) -> Result<(), String> {
    let provider_name = provider.name().to_owned();
    let daemon = Arc::new(
        Daemon::new(provider, store, options.max_sessions)
            .with_attach_idle_timeout(options.attach_idle_timeout),
    );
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
    attach_idle_timeout: Option<Duration>,
    provider: ProviderKind,
    xcode: String,
    simulator: String,
    guest_cwd: String,
    tart_binary: PathBuf,
    tart_command_timeout: Duration,
    tart_output_limit_bytes: usize,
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
        let mut attach_idle_timeout = None;
        let mut provider = ProviderKind::Mock;
        let mut xcode = String::from("16.4");
        let mut simulator = String::from("ios-18");
        let mut guest_cwd = String::from("/Users/admin/remuda");
        let mut tart_binary = PathBuf::from("tart");
        let mut tart_command_timeout = Duration::from_secs(60);
        let mut tart_output_limit_bytes = 16 * 1024;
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
                "--attach-idle-timeout-ms" => {
                    let milliseconds: u64 = value.parse().map_err(|_| {
                        "--attach-idle-timeout-ms must be 0 or an integer from 100 to 3600000"
                            .to_owned()
                    })?;
                    if milliseconds == 0 {
                        attach_idle_timeout = None;
                    } else if (100..=3_600_000).contains(&milliseconds) {
                        attach_idle_timeout = Some(Duration::from_millis(milliseconds));
                    } else {
                        return Err(
                            "--attach-idle-timeout-ms must be 0 or from 100 to 3600000".into()
                        );
                    }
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
                "--tart-command-timeout-ms" => {
                    let milliseconds: u64 = value.parse().map_err(|_| {
                        "--tart-command-timeout-ms must be an integer from 100 to 300000".to_owned()
                    })?;
                    if !(100..=300_000).contains(&milliseconds) {
                        return Err("--tart-command-timeout-ms must be from 100 to 300000".into());
                    }
                    tart_command_timeout = Duration::from_millis(milliseconds);
                }
                "--tart-output-limit-bytes" => {
                    let bytes: usize = value.parse().map_err(|_| {
                        "--tart-output-limit-bytes must be an integer from 1024 to 1048576"
                            .to_owned()
                    })?;
                    if !(1024..=1_048_576).contains(&bytes) {
                        return Err("--tart-output-limit-bytes must be from 1024 to 1048576".into());
                    }
                    tart_output_limit_bytes = bytes;
                }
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
            attach_idle_timeout,
            provider,
            xcode,
            simulator,
            guest_cwd,
            tart_binary,
            tart_command_timeout,
            tart_output_limit_bytes,
        })
    }

    fn tart_config(&self) -> TartConfig {
        TartConfig {
            binary: self.tart_binary.clone(),
            xcode: self.xcode.clone(),
            simulator: self.simulator.clone(),
            guest_cwd: self.guest_cwd.clone(),
            command_timeout: self.tart_command_timeout,
            output_limit_bytes: self.tart_output_limit_bytes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(values: &[&str]) -> Vec<String> {
        values.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn tart_command_bounds_are_configurable_inside_safe_limits() {
        let options = Options::parse(&arguments(&[
            "--provider",
            "tart",
            "--tart-command-timeout-ms",
            "1200",
            "--tart-output-limit-bytes",
            "32768",
        ]))
        .expect("valid Tart bounds");
        let config = options.tart_config();

        assert_eq!(config.command_timeout, Duration::from_millis(1200));
        assert_eq!(config.output_limit_bytes, 32 * 1024);
    }

    #[test]
    fn attach_idle_timeout_defaults_to_disabled_and_accepts_an_explicit_bound() {
        let default = Options::parse(&arguments(&[])).expect("default options");
        assert_eq!(default.attach_idle_timeout, None);

        let bounded = Options::parse(&arguments(&["--attach-idle-timeout-ms", "1500"]))
            .expect("bounded attach timeout");
        assert_eq!(
            bounded.attach_idle_timeout,
            Some(Duration::from_millis(1500))
        );

        let disabled = Options::parse(&arguments(&["--attach-idle-timeout-ms", "0"]))
            .expect("disabled attach timeout");
        assert_eq!(disabled.attach_idle_timeout, None);
    }

    #[test]
    fn attach_idle_timeout_rejects_unsafe_bounds() {
        for value in ["99", "3600001"] {
            assert!(Options::parse(&arguments(&["--attach-idle-timeout-ms", value])).is_err());
        }
    }

    #[test]
    fn tart_command_bounds_reject_unbounded_or_too_small_values() {
        let timeout = Options::parse(&arguments(&["--tart-command-timeout-ms", "99"]));
        assert!(timeout.is_err());
        let output = Options::parse(&arguments(&["--tart-output-limit-bytes", "1048577"]));
        assert!(output.is_err());
    }
}
