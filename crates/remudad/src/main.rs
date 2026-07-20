//! `remudad` command entrypoint. Network transport is intentionally introduced after the daemon contract.

use remuda_core::Provider;
use remudad::MockProvider;

fn main() {
    let command = std::env::args().nth(1).unwrap_or_else(|| "help".into());
    match command.as_str() {
        "doctor" => {
            for check in MockProvider::default().doctor() {
                println!(
                    "{}: {} — {}",
                    check.name,
                    if check.passed { "ok" } else { "failed" },
                    check.evidence
                );
            }
        }
        "serve" => println!(
            "remudad v{}: daemon contract is available; UDS transport lands in the next implementation slice.",
            env!("CARGO_PKG_VERSION")
        ),
        _ => eprintln!("Usage: remudad <doctor|serve>"),
    }
}
