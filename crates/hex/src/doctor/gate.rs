//! The gate rows of `hex doctor`: one `gate` row (state, origin, paired, `kid`,
//! pin match, last head) and one `gate_extension` warning when a
//! Chromium-family profile holds the Claude browser extension's
//! native-messaging host. Both appear only where the console bundle is
//! installed and the gate has a state directory, so every other machine's
//! output is unchanged. The rows read the gate's files and never contact the
//! daemon.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::settings::{SettingsFile, home_dir};
use crate::console::activity::lock::pid_alive;
use crate::gate::proto::{self, AuditHead, GateFile, GateState, KeyState};
use crate::gate::trust::{self, Pin, Trust};
use crate::gate::verify::VerifyError;
use crate::paths::{self, Dirs};

/// The most a file is read for; the daemon's files are far smaller.
const READ_LIMIT: u64 = 4 * 1024 * 1024;
/// The name the console bundle's MCP server is installed under.
const SERVER: &str = "hex-mcp";
/// Profile directories of Chromium-family browsers below the config base: Linux names first, then macOS's.
const PROFILES: [&str; 12] = [
    "google-chrome",
    "google-chrome-beta",
    "google-chrome-unstable",
    "chromium",
    "BraveSoftware/Brave-Browser",
    "microsoft-edge",
    "vivaldi",
    "Google/Chrome",
    "Google/Chrome Beta",
    "Chromium",
    "Microsoft Edge",
    "Vivaldi",
];
/// The prefix of the Claude extension's native-messaging manifest names, lower case.
const HOST_PREFIX: &str = "com.anthropic.claude";
/// How much of an audit head's hash a row prints.
const HEAD_SHOWN: usize = 12;

/// One doctor row, in the shape of the other checks: `{id, status, detail}`.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Row {
    id: &'static str,
    status: &'static str,
    detail: String,
}

impl Row {
    fn new(id: &'static str, status: &'static str, detail: String) -> Self {
        Self { id, status, detail }
    }

    pub(super) fn to_json(&self) -> Value {
        json!({"id": self.id, "status": self.status, "detail": self.detail})
    }

    pub(super) fn line(&self) -> String {
        format!("doctor: {} {}: {}", self.status, self.id, self.detail)
    }
}

/// The text of `path`, `None` when it is missing, unreadable or over the limit.
fn read_small(path: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(READ_LIMIT)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

fn read_wire<T: DeserializeOwned>(path: &Path) -> Option<T> {
    proto::from_slice(read_small(path)?.as_bytes()).ok()
}

/// True when the console bundle is installed: its `hex-mcp` server is named in the project's `.mcp.json`,
/// the user's `~/.claude.json` or one of the settings files.
fn console_installed(root: &Path, files: &[SettingsFile]) -> bool {
    let named = |text: String| text.contains(&format!("\"{SERVER}\""));
    let in_settings = files.iter().any(|file| {
        file.data
            .as_ref()
            .is_some_and(|data| named(Value::Object(data.clone()).to_string()))
    });
    in_settings
        || [root.join(".mcp.json"), home_dir().join(".claude.json")]
            .iter()
            .filter_map(|path| read_small(path))
            .any(named)
}

/// The daemon's run file when its process still exists.
fn live_daemon(dirs: &Dirs) -> Option<GateFile> {
    read_wire::<GateFile>(&dirs.run().join("gate.json")).filter(|file| pid_alive(file.pid))
}

fn short(kid: &str) -> &str {
    kid.get(..kid.len().min(32)).unwrap_or(kid)
}

/// What the trust file and the pin say about each other, and whether it is a problem.
fn pin_state(trust: &Result<Trust, VerifyError>, pin: &Result<Pin, VerifyError>) -> (String, bool) {
    match (trust, pin) {
        (Ok(trust), Ok(pin)) => match trust.active() {
            Some(active) if active.kid == pin.kid => ("pin match".to_owned(), false),
            Some(active) => (
                format!(
                    "pin mismatch (pin {}, trust {})",
                    short(&pin.kid),
                    short(&active.kid)
                ),
                true,
            ),
            None => ("trust file has no active key".to_owned(), true),
        },
        (Err(VerifyError::TrustMissing), Err(_)) => ("no pin, no trust file".to_owned(), false),
        (Ok(_), Err(_)) => ("no pin".to_owned(), true),
        (Err(VerifyError::TrustMissing), Ok(_)) => ("trust file missing".to_owned(), true),
        (Err(_), _) => ("trust file invalid".to_owned(), true),
    }
}

/// The `gate` row.
fn gate_row(dirs: &Dirs) -> Row {
    let daemon = live_daemon(dirs);
    let trust = trust::load_trust(&dirs.state().join("trust.json"));
    let pin = trust::load_pin(&dirs.config().join("gate-pin.json"));
    let head = read_wire::<AuditHead>(&dirs.state().join("audit.head"));
    let mut problem = false;

    let state = match daemon.as_ref().map(|file| file.state) {
        Some(GateState::Running) => "running",
        Some(GateState::Draining) => "draining",
        None => "not running",
    };
    let origin = daemon
        .as_ref()
        .map_or("unknown", |file| file.origin.as_str());
    let paired = match &daemon {
        Some(file) => {
            problem |= !file.paired || file.key == KeyState::Missing;
            if file.paired { "yes" } else { "no" }
        }
        None => "unknown",
    };
    let active = trust.as_ref().ok().and_then(|trust| trust.active());
    let kid = daemon
        .as_ref()
        .and_then(|file| file.kid.as_deref())
        .or_else(|| active.map(|key| key.kid.as_str()))
        .map_or("none", short);
    let (pin_text, pin_problem) = pin_state(&trust, &pin);
    problem |= pin_problem;
    let head = head.map_or_else(
        || "none".to_owned(),
        |head| {
            let shown: String = head.head.chars().take(HEAD_SHOWN).collect();
            format!("{} {shown}", head.seq)
        },
    );
    let key = match daemon.as_ref().map(|file| file.key) {
        Some(KeyState::Missing) => "; signing key missing",
        _ => "",
    };
    let detail = format!(
        "gate {state}; origin {origin}; paired {paired}; kid {kid}; {pin_text}; last head {head}{key}"
    );
    Row::new("gate", if problem { "warn" } else { "ok" }, detail)
}

/// The Claude extension's native-messaging manifests in the Chromium-family profiles below `config_base`, sorted.
fn extension_hosts(config_base: &Path) -> Vec<PathBuf> {
    // `chromium` and `Chromium` are one directory on a case-insensitive file system: read each once.
    let mut read = Vec::new();
    let mut found: Vec<PathBuf> = PROFILES
        .iter()
        .map(|profile| config_base.join(profile).join("NativeMessagingHosts"))
        .filter(|dir| {
            fs::canonicalize(dir).is_ok_and(|real| {
                let first = !read.contains(&real);
                read.push(real);
                first
            })
        })
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flat_map(|entries| entries.flatten().map(|entry| entry.path()))
        .filter(|path| {
            let named = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.to_lowercase().starts_with(HOST_PREFIX));
            named
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect();
    found.sort();
    found
}

/// The `gate_extension` warning, `None` when no profile holds the host.
fn extension_row(dirs: &Dirs) -> Option<Row> {
    let hosts = extension_hosts(dirs.config().parent()?);
    if hosts.is_empty() {
        return None;
    }
    let listed: Vec<String> = hosts
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    Some(Row::new(
        "gate_extension",
        "warn",
        format!(
            "the Claude browser extension's native-messaging host is installed ({}); an agent that drives that browser can reach the gate's pages, so pair the gate from a profile without an agent extension",
            listed.join(", ")
        ),
    ))
}

/// The gate rows for the project at `root`: none without the console bundle or the gate's state directory.
pub(super) fn rows(root: &Path, files: &[SettingsFile]) -> Vec<Row> {
    let Ok(dirs) = paths::dirs() else {
        return Vec::new();
    };
    if !dirs.state().is_dir() || !console_installed(root, files) {
        return Vec::new();
    }
    let mut rows = vec![gate_row(dirs)];
    rows.extend(extension_row(dirs));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_name_is_the_claude_hosts_or_not() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("chromium/NativeMessagingHosts");
        fs::create_dir_all(&dir).expect("mkdir");
        for name in [
            "com.anthropic.claude_browser_extension.json",
            "COM.ANTHROPIC.CLAUDE_CODE_BROWSER_EXTENSION.JSON",
            "com.anthropic.claude_notes.txt",
            "org.keepassxc.keepassxc_browser.json",
        ] {
            fs::write(dir.join(name), "{}").expect("write");
        }
        let names: Vec<String> = extension_hosts(tmp.path())
            .iter()
            .filter_map(|path| path.file_name()?.to_str().map(str::to_owned))
            .collect();
        assert_eq!(
            names,
            [
                "COM.ANTHROPIC.CLAUDE_CODE_BROWSER_EXTENSION.JSON",
                "com.anthropic.claude_browser_extension.json"
            ]
        );
    }

    /// On a case-insensitive file system (Windows, macOS) `chromium` and `Chromium` are one
    /// directory; a link stands in for that here.
    #[cfg(unix)]
    #[test]
    fn a_profile_directory_reached_by_two_names_is_read_once() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("chromium/NativeMessagingHosts");
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(
            dir.join("com.anthropic.claude_browser_extension.json"),
            "{}",
        )
        .expect("write");
        // A case-insensitive file system (macOS) already makes `Chromium` the same directory.
        if !tmp.path().join("Chromium").exists() {
            std::os::unix::fs::symlink(tmp.path().join("chromium"), tmp.path().join("Chromium"))
                .expect("link");
        }
        assert_eq!(
            extension_hosts(tmp.path()),
            [dir.join("com.anthropic.claude_browser_extension.json")]
        );
    }

    #[test]
    fn a_row_prints_as_the_other_checks_do() {
        let row = Row::new("gate", "ok", "x".to_owned());
        assert_eq!(row.line(), "doctor: ok gate: x");
        assert_eq!(
            row.to_json(),
            json!({"id": "gate", "status": "ok", "detail": "x"})
        );
    }
}
