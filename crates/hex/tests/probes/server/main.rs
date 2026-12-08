//! The probe MCP server and hook helper: `probe-server <role> ...`.
//!
//! Roles: `serve` (MCP over stdio), `record` (command hook), `http` and `hook`
//! (the C-3043 transport pair), `idle-wait` (the `asyncRewake` waiter). The
//! spool is a directory a probe drops one marker file into; dot files are
//! ignored, so a writer stages `.name` and renames it.

mod http;
mod idle_wait;
mod record;
mod serve;
mod spool;

use std::process::ExitCode;

/// A role of `probe-server <role> ...`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Serve,
    Record,
    Http,
    Hook,
    IdleWait,
}

impl Role {
    fn parse(name: &str) -> Option<Self> {
        match name {
            "serve" => Some(Self::Serve),
            "record" => Some(Self::Record),
            "http" => Some(Self::Http),
            "hook" => Some(Self::Hook),
            "idle-wait" => Some(Self::IdleWait),
            _ => None,
        }
    }
}

/// The value after `name`, if the flag is present with a value.
fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let at = args.iter().position(|arg| arg == name)?;
    args.get(at + 1).map(String::as_str)
}

/// The usage failure of this binary: an `Error:` line, a `Fix:` line, exit 2.
fn usage(error: &str, fix: &str) -> ExitCode {
    eprintln!("Error: {error}");
    eprintln!("Fix: {fix}");
    ExitCode::from(2)
}

fn run(role: Role, args: &[String]) -> ExitCode {
    match role {
        Role::Serve => serve::run(args),
        Role::Record => record::run(args),
        Role::Http => http::run_server(args),
        Role::Hook => http::run_hook(args),
        Role::IdleWait => idle_wait::run(args),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(role) = args.first().and_then(|name| Role::parse(name)) else {
        return usage(
            "expected a role: serve, record, http, hook or idle-wait",
            "run `probe-server <role> ...`",
        );
    };
    run(role, args.get(1..).unwrap_or_default())
}
