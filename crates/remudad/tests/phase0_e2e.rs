//! Phase 0 public-boundary harness checks.

mod support;

use std::path::Path;
use std::process::Command;
use support::{DaemonProcess, HarnessDirectory};

#[test]
fn harness_captures_intentional_startup_failure() {
    let directory = HarnessDirectory::new("p0").expect("harness directory");
    let output = Command::new(env!("CARGO_BIN_EXE_remudad"))
        .args(["serve", "--provider", "not-a-provider", "--state-dir"])
        .arg(directory.path.join("state"))
        .output()
        .expect("spawn intentionally invalid daemon");

    assert!(!output.status.success(), "invalid startup must fail");
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 diagnostic");
    assert!(
        stderr.contains("--provider must be mock or tart"),
        "startup failure must retain useful evidence: {stderr}"
    );
}

#[test]
fn harness_observes_protocol_rejection_and_reaps_forced_exit() {
    let mut daemon = DaemonProcess::start_mock("p0").expect("mock daemon starts");

    let incompatible = daemon
        .call_v1("HELLO\t2\t0\n")
        .expect("incompatible request receives a response");
    assert!(incompatible.contains("ERR\tauthor-actionable\twire"));
    assert!(incompatible.ends_with("END\n"));

    let sessions = daemon.call_v1("PS\n").expect("inspect sessions");
    assert_eq!(sessions, "OK\tEMPTY\nEND\n");

    let status = daemon
        .force_exit_and_observe()
        .expect("harness detects and reaps forced exit");
    assert!(!status.success(), "forced daemon exit cannot look clean");
}

#[test]
fn harness_directory_is_scoped_to_a_real_path() {
    let directory = HarnessDirectory::new("p0").expect("harness directory");
    assert!(Path::new(&directory.path).is_dir());
}
