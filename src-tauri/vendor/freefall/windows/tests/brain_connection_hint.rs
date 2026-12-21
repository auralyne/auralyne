//! public #1213: the binary, with no brain listening and no bundled brain
//! next to it (a cargo build), says how to start one; a peer that accepts
//! and fails the handshake keeps its own error. Loopback and --fake only.

use std::net::TcpListener;
use std::process::Command;

fn run(url: &str) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_freefall-windows"))
        .args(["--fake", "--brain", url])
        .output()
        .unwrap();
    (output.status.code(), String::from_utf8(output.stderr).unwrap())
}

#[test]
fn a_refused_brain_says_how_to_start_one() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("ws://{}/v1/session", listener.local_addr().unwrap());
    drop(listener);
    let (code, error) = run(&url);
    assert_eq!(code, Some(1));
    assert!(error.contains("cannot reach the brain:"), "{error}");
    assert!(error.contains("freefall-brain.cmd"), "{error}");
}

#[test]
fn a_failed_handshake_keeps_its_own_error() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("ws://{}/v1/session", listener.local_addr().unwrap());
    let peer = std::thread::spawn(move || {
        let (connection, _) = listener.accept().unwrap();
        connection.shutdown(std::net::Shutdown::Both).unwrap();
    });
    let (code, error) = run(&url);
    peer.join().unwrap();
    assert_eq!(code, Some(1));
    assert!(error.contains("handshake failed:"), "{error}");
    assert!(!error.contains("freefall-brain.cmd"), "{error}");
}
