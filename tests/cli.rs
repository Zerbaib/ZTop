//! End-to-end tests of the binary.

use std::{
    io::Write,
    process::{Command, Output, Stdio},
    thread,
    time::Duration,
};

const ZTOP: &str = env!("CARGO_BIN_EXE_ztop");

fn ztop(args: &[&str]) -> Output {
    Command::new(ZTOP).args(args).stdin(Stdio::null()).output().unwrap()
}

#[test]
fn prints_the_default_configuration() {
    let output = ztop(&["--print-config"]);
    assert!(output.status.success());
    assert!(String::from_utf8(output.stdout).unwrap().contains("theme = \"dark\""));
}

#[test]
fn reports_configuration_errors() {
    let output = ztop(&["--config", "/nonexistent/ztop.toml"]);
    assert!(!output.status.success());
    assert!(String::from_utf8(output.stderr).unwrap().contains("ztop: /nonexistent/ztop.toml"));
}

/// Runs the monitor in a pseudo terminal provided by `script` (util-linux).
#[test]
fn runs_in_a_terminal_and_restores_it() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    std::fs::write(&config, "interval_ms = 250").unwrap();
    let command = format!("stty rows 40 cols 120; '{ZTOP}' --config '{}'", config.display());
    let mut child = Command::new("script")
        .args(["-qefc", &command, "/dev/null"])
        .env("TERM", "xterm-256color")
        .env("SHELL", "/bin/sh")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    thread::sleep(Duration::from_millis(1500));
    stdin.write_all(b"q").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let screen = String::from_utf8_lossy(&output.stdout);
    assert!(screen.contains("ZTOP"));
    assert!(screen.contains("\x1b[?1000l"), "the mouse capture was not released");
    assert!(screen.contains("\x1b[?1049l"), "the alternate screen was not left");
}
