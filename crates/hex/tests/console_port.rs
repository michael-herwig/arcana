//! Which port the console binds (`--port`, `HEX_CONSOLE_PORT`).

#![expect(clippy::expect_used, reason = "test helpers stop at the first failure")]

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use std::ffi::OsStr;
use std::net::{Ipv4Addr, TcpListener};
use std::process::Stdio;

use console_common::{Server, TempRepo, hex_command};

const VAR: &str = "HEX_CONSOLE_PORT";

/// A port that was free a moment ago.
fn free_port() -> u16 {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .port()
}

fn start(repo: &TempRepo, flags: &[&str], env: &str) -> Server {
    Server::start_with_env(repo, flags, &[(VAR, OsStr::new(env))]).expect("starts")
}

fn warnings(server: &Server) -> Vec<&String> {
    let lines = server.stderr_lines().iter();
    lines.filter(|line| line.starts_with("warning:")).collect()
}

#[test]
fn the_flag_sets_the_port_and_wins_over_the_variable() {
    let repo = TempRepo::new();
    let port = free_port();
    // An unusable variable is not read when the flag is there.
    let server = start(&repo, &["--port", &port.to_string()], "nonsense");
    assert_eq!(server.port(), port);
    assert_eq!(warnings(&server), Vec::<&String>::new());
}

#[test]
fn the_variable_sets_the_port_and_empty_counts_as_unset() {
    let repo = TempRepo::new();
    let port = free_port();
    assert_eq!(start(&repo, &[], &port.to_string()).port(), port);
    let server = start(&repo, &[], "");
    assert_ne!(server.port(), 0);
    assert_eq!(warnings(&server), Vec::<&String>::new());
}

#[test]
fn a_taken_port_gives_a_free_one_one_warning_and_links_with_the_real_port() {
    let repo = TempRepo::new();
    let held = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("holds a port");
    let wanted = held.local_addr().expect("an address").port();
    let server = start(&repo, &["--port", &wanted.to_string()], "");
    let real = server.port();
    assert_ne!(real, wanted);
    let warnings = warnings(&server);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let line = warnings.first().expect("one");
    assert!(line.contains(&format!("127.0.0.1:{wanted} (")), "{line}");
    assert!(line.contains(&format!("127.0.0.1:{real}")), "{line}");
    let url = server.first_hop_url().expect("a link");
    assert!(url.contains(&format!(":{real}/")), "{url}");
}

#[test]
fn a_value_outside_the_range_is_a_usage_error_naming_its_source() {
    let repo = TempRepo::new();
    let cases: [(&[&str], &str, &str); 5] = [
        (&["--port", "0"], "", "--port"),
        (&["--port", "65536"], "", "--port"),
        (&[], "0", VAR),
        (&[], "65536", VAR),
        (&[], "http", VAR),
    ];
    for (flags, env, source) in cases {
        let output = hex_command()
            .arg("--root")
            .arg(repo.root())
            .arg("mcp")
            .args(flags)
            .env(VAR, env)
            .stdin(Stdio::null())
            .output()
            .expect("runs");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{flags:?} {env:?}: {stderr}");
        assert!(stderr.contains(source), "{flags:?} {env:?}: {stderr}");
        assert_eq!(output.stdout, b"");
    }
}
