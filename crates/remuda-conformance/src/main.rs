use std::path::Path;

fn main() {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    let result = match arguments.as_slice() {
        [command] if command == "decode-only" => remuda_conformance::decode_only(default_root()),
        [command, root] if command == "decode-only" => remuda_conformance::decode_only(root),
        [command] if command == "mock-daemon" => {
            remuda_conformance::mock_daemon_scenarios(default_root())
                .map(|()| remuda_conformance::DecodeOnlyReport { fixture_count: 2 })
        }
        [command, root] if command == "mock-daemon" => {
            remuda_conformance::mock_daemon_scenarios(root)
                .map(|()| remuda_conformance::DecodeOnlyReport { fixture_count: 2 })
        }
        [command, daemon_binary] if command == "mock-daemon-process" => {
            remuda_conformance::mock_daemon_process_capacity_scenario(
                default_root(),
                daemon_binary,
            )
            .map(|()| remuda_conformance::DecodeOnlyReport { fixture_count: 1 })
        }
        [command, daemon_binary, root] if command == "mock-daemon-process" => {
            remuda_conformance::mock_daemon_process_capacity_scenario(root, daemon_binary)
                .map(|()| remuda_conformance::DecodeOnlyReport { fixture_count: 1 })
        }
        _ => Err("usage: remuda-conformance <decode-only|mock-daemon|mock-daemon-process REMUDAD_BIN> [CONFORMANCE_ROOT]".into()),
    };
    match result {
        Ok(report) => println!("conformance: {} fixture mode passed", report.fixture_count),
        Err(error) => {
            eprintln!("remuda-conformance: {error}");
            std::process::exit(2);
        }
    }
}

fn default_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("crate lives under workspace crates directory")
        .join("conformance")
}
