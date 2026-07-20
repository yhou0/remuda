//! Thin client entrypoint. It owns no scheduling state; daemon hosts do.

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("mcp") if std::env::args().nth(2).as_deref() == Some("serve") => {
            println!(
                r#"{{"jsonrpc":"2.0","method":"remuda/ready","params":{{"protocol_version":"0.1","status":"scaffold"}}}}"#
            );
        }
        Some("version" | "--version" | "-V") => {
            println!("remuda {}", env!("CARGO_PKG_VERSION"));
        }
        _ => eprintln!(
            "Usage: remuda <version|mcp serve>\n\nThe v0.1 scaffold defines the CLI boundary; daemon transport is the next slice."
        ),
    }
}
