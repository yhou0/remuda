use std::path::Path;

fn main() {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    let result = match arguments.as_slice() {
        [command] if command == "decode-only" => remuda_conformance::decode_only(default_root()),
        [command, root] if command == "decode-only" => remuda_conformance::decode_only(root),
        _ => Err("usage: remuda-conformance decode-only [CONFORMANCE_ROOT]".into()),
    };
    match result {
        Ok(report) => println!("decode-only: {} fixtures passed", report.fixture_count),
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
