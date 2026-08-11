use remuda_fixture::{read_frame, write_frame};
use std::io::{BufReader, Write};
use std::process::{Command, Stdio};

#[test]
fn fixture_binary_preserves_its_nonce_identity_and_deterministic_exit() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_remuda-fixture"))
        .args([
            "--session-id",
            "ses-fixture-e2e",
            "--attempt-id",
            "att-fixture-e2e",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn fixture binary");
    let mut stdin = child.stdin.take().expect("fixture stdin");
    let stdout = child.stdout.take().expect("fixture stdout");
    let mut stdout = BufReader::new(stdout);

    write_frame(&mut stdin, b"PING").expect("write first PING");
    stdin.flush().expect("flush first PING");
    let first = read_frame(&mut stdout)
        .expect("read first PING response")
        .expect("fixture PING response");
    let nonce = first
        .strip_prefix(b"PONG\0")
        .expect("PONG response includes fixture nonce")
        .to_vec();
    assert!(!nonce.is_empty(), "fixture nonce must be non-empty");

    write_frame(&mut stdin, b"IDENTITY").expect("write identity request");
    stdin.flush().expect("flush identity request");
    assert_eq!(
        read_frame(&mut stdout).expect("read identity response"),
        Some(b"IDENTITY\0ses-fixture-e2e\0att-fixture-e2e".to_vec())
    );

    write_frame(&mut stdin, b"PING").expect("write second PING");
    stdin.flush().expect("flush second PING");
    assert_eq!(
        read_frame(&mut stdout).expect("read second PING response"),
        Some([b"PONG\0".as_slice(), nonce.as_slice()].concat())
    );

    write_frame(&mut stdin, b"EXIT\x007").expect("write exit request");
    stdin.flush().expect("flush exit request");
    assert_eq!(
        read_frame(&mut stdout).expect("read exit acknowledgement"),
        Some(b"EXIT_OK\x007".to_vec())
    );
    drop(stdin);
    let status = child.wait().expect("reap fixture binary");
    assert_eq!(status.code(), Some(7));
}
