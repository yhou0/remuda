#![allow(dead_code)]

use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const STARTUP_TIMEOUT: Duration = Duration::from_secs(15);
static SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub struct HarnessDirectory {
    pub path: PathBuf,
}

impl HarnessDirectory {
    pub fn new(prefix: &str) -> Result<Self, String> {
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("remudad crate lives below the workspace root");
        let path = workspace_root
            .join("target")
            .join(format!("{prefix}-{}-{sequence}", std::process::id()));
        fs::create_dir(&path).map_err(|error| format!("create harness directory: {error}"))?;
        Ok(Self { path })
    }
}

impl Drop for HarnessDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub struct DaemonProcess {
    _directory: HarnessDirectory,
    child: Child,
    socket: PathBuf,
}

impl DaemonProcess {
    pub fn start_mock(prefix: &str) -> Result<Self, String> {
        Self::start_mock_with_max_sessions(prefix, 2)
    }

    pub fn start_mock_with_max_sessions(prefix: &str, max_sessions: usize) -> Result<Self, String> {
        let directory = HarnessDirectory::new(prefix)?;
        let state_dir = directory.path.join("state");
        Self::start_mock_with_directory_and_max_sessions(directory, &state_dir, max_sessions)
    }

    pub fn start_mock_with_state(prefix: &str, state_dir: &Path) -> Result<Self, String> {
        let directory = HarnessDirectory::new(prefix)?;
        Self::start_mock_with_directory(directory, state_dir)
    }

    pub fn start_tart(prefix: &str, tart_binary: &Path) -> Result<Self, String> {
        Self::start_tart_with_command_timeout(prefix, tart_binary, 60_000)
    }

    pub fn start_tart_with_command_timeout(
        prefix: &str,
        tart_binary: &Path,
        command_timeout_ms: u64,
    ) -> Result<Self, String> {
        let directory = HarnessDirectory::new(prefix)?;
        let state_dir = directory.path.join("state");
        Self::start_tart_with_directory(directory, &state_dir, tart_binary, command_timeout_ms)
    }

    pub fn start_tart_with_state(
        prefix: &str,
        state_dir: &Path,
        tart_binary: &Path,
    ) -> Result<Self, String> {
        let directory = HarnessDirectory::new(prefix)?;
        Self::start_tart_with_directory(directory, state_dir, tart_binary, 60_000)
    }

    fn start_tart_with_directory(
        directory: HarnessDirectory,
        state_dir: &Path,
        tart_binary: &Path,
        command_timeout_ms: u64,
    ) -> Result<Self, String> {
        let socket = directory.path.join("remudad.sock");
        let child = Command::new(env!("CARGO_BIN_EXE_remudad"))
            .args(["serve", "--provider", "tart", "--state-dir"])
            .arg(state_dir)
            .arg("--socket")
            .arg(&socket)
            .arg("--tart-bin")
            .arg(tart_binary)
            .arg("--tart-command-timeout-ms")
            .arg(command_timeout_ms.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("spawn Tart daemon: {error}"))?;
        let mut daemon = Self {
            _directory: directory,
            child,
            socket,
        };
        daemon.wait_for_socket()?;
        Ok(daemon)
    }

    fn start_mock_with_directory(
        directory: HarnessDirectory,
        state_dir: &Path,
    ) -> Result<Self, String> {
        Self::start_mock_with_directory_and_max_sessions(directory, state_dir, 2)
    }

    fn start_mock_with_directory_and_max_sessions(
        directory: HarnessDirectory,
        state_dir: &Path,
        max_sessions: usize,
    ) -> Result<Self, String> {
        let socket = directory.path.join("remudad.sock");
        let child = Command::new(env!("CARGO_BIN_EXE_remudad"))
            .args(["serve", "--provider", "mock", "--state-dir"])
            .arg(state_dir)
            .arg("--socket")
            .arg(&socket)
            .arg("--max-sessions")
            .arg(max_sessions.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("spawn daemon: {error}"))?;
        let mut daemon = Self {
            _directory: directory,
            child,
            socket,
        };
        daemon.wait_for_socket()?;
        Ok(daemon)
    }

    pub fn call_v1(&mut self, request: &str) -> Result<String, String> {
        self.assert_running()?;
        let mut stream = self.connect()?;
        stream
            .write_all(request.as_bytes())
            .map_err(|error| format!("write v1 request: {error}"))?;
        stream
            .shutdown(std::net::Shutdown::Write)
            .map_err(|error| format!("finish v1 request: {error}"))?;
        let mut response = String::new();
        stream
            .take(128 * 1024)
            .read_to_string(&mut response)
            .map_err(|error| format!("read v1 response: {error}"))?;
        Ok(response)
    }

    pub fn call_v2(&mut self, request: &[u8]) -> Result<Vec<u8>, String> {
        self.assert_running()?;
        let mut stream = self.connect()?;
        stream
            .write_all(request)
            .map_err(|error| format!("write v2 request: {error}"))?;
        stream
            .shutdown(std::net::Shutdown::Write)
            .map_err(|error| format!("finish v2 request: {error}"))?;
        read_v2_frame(&mut stream)
    }

    pub fn call_v2_after_hello(&mut self, request: &[u8]) -> Result<Vec<u8>, String> {
        self.assert_running()?;
        let mut stream = self.connect()?;
        let hello = hello_frame();
        stream
            .write_all(&hello)
            .map_err(|error| format!("write v2 Hello request: {error}"))?;
        let hello_response = read_v2_frame(&mut stream)?;
        let hello_response = String::from_utf8(hello_response)
            .map_err(|error| format!("decode Hello response: {error}"))?;
        if !hello_response.contains(r#""ok":true"#) {
            return Err(format!("v2 Hello negotiation failed: {hello_response}"));
        }
        stream
            .write_all(request)
            .map_err(|error| format!("write negotiated v2 request: {error}"))?;
        stream
            .shutdown(std::net::Shutdown::Write)
            .map_err(|error| format!("finish negotiated v2 request: {error}"))?;
        read_v2_frame(&mut stream)
    }

    pub fn connect_v2_after_hello(&mut self) -> Result<UnixStream, String> {
        self.assert_running()?;
        let mut stream = self.connect()?;
        stream
            .write_all(&hello_frame())
            .map_err(|error| format!("write v2 Hello request: {error}"))?;
        let response = String::from_utf8(read_v2_frame(&mut stream)?)
            .map_err(|error| format!("decode Hello response: {error}"))?;
        if !response.contains(r#""ok":true"#) {
            return Err(format!("v2 Hello negotiation failed: {response}"));
        }
        Ok(stream)
    }

    pub fn assert_running(&mut self) -> Result<(), String> {
        match self
            .child
            .try_wait()
            .map_err(|error| format!("observe daemon: {error}"))?
        {
            None => Ok(()),
            Some(status) => Err(format!(
                "daemon exited unexpectedly with {status}: {}",
                self.stderr()
            )),
        }
    }

    pub fn force_exit_and_observe(&mut self) -> Result<ExitStatus, String> {
        self.child
            .kill()
            .map_err(|error| format!("force daemon exit: {error}"))?;
        let status = self
            .child
            .wait()
            .map_err(|error| format!("reap forced daemon exit: {error}"))?;
        let observation = self
            .assert_running()
            .expect_err("harness must observe exit");
        if !observation.contains("exited unexpectedly") {
            return Err(format!("unexpected exit evidence: {observation}"));
        }
        Ok(status)
    }

    fn wait_for_socket(&mut self) -> Result<(), String> {
        let deadline = Instant::now() + STARTUP_TIMEOUT;
        loop {
            if let Some(status) = self
                .child
                .try_wait()
                .map_err(|error| format!("observe daemon startup: {error}"))?
            {
                return Err(format!(
                    "daemon exited during startup with {status}: {}",
                    self.stderr()
                ));
            }
            if UnixStream::connect(&self.socket).is_ok() {
                return Ok(());
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return Err("daemon did not create its Unix socket before timeout".into());
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn connect(&self) -> Result<UnixStream, String> {
        UnixStream::connect(&self.socket)
            .map_err(|error| format!("connect to daemon socket: {error}"))
    }

    fn stderr(&mut self) -> String {
        let mut output = String::new();
        if let Some(mut stderr) = self.child.stderr.take() {
            let _ = stderr.read_to_string(&mut output);
        }
        output.trim().to_owned()
    }
}

fn hello_frame() -> Vec<u8> {
    let json = r#"{"protocol":{"major":2,"minor":0},"request_id":"req-test-hello","operation":"Hello","body":{"client_name":"remudad-e2e","supported_versions":[{"major":2,"minor":0}]}}"#;
    let length = u32::try_from(json.len()).expect("test Hello fits in a v2 frame");
    let mut framed = Vec::with_capacity(4 + json.len());
    framed.extend_from_slice(&length.to_be_bytes());
    framed.extend_from_slice(json.as_bytes());
    framed
}

pub fn read_v2_frame(stream: &mut UnixStream) -> Result<Vec<u8>, String> {
    let mut length = [0_u8; 4];
    stream
        .read_exact(&mut length)
        .map_err(|error| format!("read v2 response length: {error}"))?;
    let length = u32::from_be_bytes(length) as usize;
    if length > 256 * 1024 {
        return Err(format!("v2 response exceeds test limit: {length} bytes"));
    }
    let mut response = vec![0_u8; length];
    stream
        .read_exact(&mut response)
        .map_err(|error| format!("read v2 response body: {error}"))?;
    Ok(response)
}

pub fn write_v2_frame(stream: &mut UnixStream, json: &str) -> Result<(), String> {
    let length = u32::try_from(json.len()).map_err(|_| "v2 test request is too large")?;
    stream
        .write_all(&length.to_be_bytes())
        .and_then(|()| stream.write_all(json.as_bytes()))
        .map_err(|error| format!("write v2 request: {error}"))
}

impl Drop for DaemonProcess {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
