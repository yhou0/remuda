use remuda_fixture::{Fixture, FixtureAction, process_nonce, read_frame, write_frame};
use std::path::PathBuf;

fn main() {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    if let Err(error) = run(&arguments) {
        eprintln!("remuda-fixture: {error}");
        std::process::exit(2);
    }
}

fn run(arguments: &[String]) -> Result<(), String> {
    let mut workspace = None;
    let mut session_id = String::from("unknown-session");
    let mut attempt_id = String::from("unknown-attempt");
    let mut index = 0;
    while index < arguments.len() {
        let value = arguments
            .get(index + 1)
            .ok_or_else(|| format!("missing value for {}", arguments[index]))?;
        match arguments[index].as_str() {
            "--workspace" => workspace = Some(PathBuf::from(value)),
            "--session-id" => session_id.clone_from(value),
            "--attempt-id" => attempt_id.clone_from(value),
            option => return Err(format!("unknown option {option}")),
        }
        index += 2;
    }
    let fixture = Fixture::new(process_nonce(), session_id, attempt_id, workspace)
        .map_err(|error| error.to_string())?;
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    while let Some(request) = read_frame(&mut reader).map_err(|error| error.to_string())? {
        match fixture
            .handle(&request)
            .map_err(|error| error.to_string())?
        {
            FixtureAction::Respond(response) => {
                write_frame(&mut writer, &response).map_err(|error| error.to_string())?;
            }
            FixtureAction::RespondThenSleep(response, duration) => {
                write_frame(&mut writer, &response).map_err(|error| error.to_string())?;
                std::thread::sleep(duration);
            }
            FixtureAction::RespondThenExit(response, status) => {
                write_frame(&mut writer, &response).map_err(|error| error.to_string())?;
                std::io::Write::flush(&mut writer).map_err(|error| error.to_string())?;
                std::process::exit(status);
            }
        }
        std::io::Write::flush(&mut writer).map_err(|error| error.to_string())?;
    }
    Ok(())
}
