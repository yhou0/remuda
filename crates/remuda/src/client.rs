use remuda_wire::{MAX_FRAME_BYTES, Request, encode_request};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;

/// Sends one request over a Unix socket and prints the daemon's line response.
pub fn call(socket: &Path, request: &Request) -> Result<(), String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|error| format!("cannot connect to {}: {error}", socket.display()))?;
    stream
        .write_all(encode_request(request).as_bytes())
        .map_err(|error| io_error(&error))?;
    stream.write_all(b"\n").map_err(|error| io_error(&error))?;
    stream
        .shutdown(std::net::Shutdown::Write)
        .map_err(|error| io_error(&error))?;
    let mut response = String::new();
    stream
        .take((MAX_FRAME_BYTES * 8) as u64)
        .read_to_string(&mut response)
        .map_err(|error| io_error(&error))?;
    print_response(&response)
}

fn print_response(response: &str) -> Result<(), String> {
    let lines: Vec<_> = response.lines().collect();
    if lines.last() != Some(&"END") {
        return Err("daemon sent an incomplete response".into());
    }
    for line in &lines[..lines.len() - 1] {
        if let Some(error) = line.strip_prefix("ERR\t") {
            eprintln!("error: {}", error.replace('\t', " | "));
            continue;
        }
        println!(
            "{}",
            line.strip_prefix("OK\t")
                .unwrap_or(line)
                .replace('\t', " | ")
        );
    }
    Ok(())
}

fn io_error(error: &std::io::Error) -> String {
    format!("Unix socket I/O error: {error}")
}
