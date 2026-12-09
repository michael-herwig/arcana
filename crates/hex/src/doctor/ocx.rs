//! The ocx rows of `hex doctor`: the resolved `ocx` and its version floor, verification in
//! force, `OCX_*` and `HEX_*` keys in project files, guard readiness, the allow rule and the
//! embedded version. No row is ever `fail`, so none changes the exit status; without `ocx`
//! on `PATH` each ocx-bound row reads `missing`. Values of env keys are never read out.

use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use super::checks::{Check, find_on_path};
use super::settings::{SettingsFile, allow, compiled_rule, home_dir};
use crate::proc::{self, EnvFilter};

/// The oldest `ocx` the hook argv works with.
const FLOOR: [u64; 3] = [0, 6, 8];
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Exit status of `ocx exec` for a package missing from the cache while offline.
const COLD: i32 = 81;
const DEADLINE: Duration = Duration::from_secs(10);
/// A repo-controlled or ocx-home file is read up to this many bytes: a FIFO or `/dev/zero` named
/// like one must not hang or exhaust `doctor`.
const MAX_READ: u64 = 1 << 20;

pub(super) fn rows(root: &Path, files: &[SettingsFile]) -> Vec<Check> {
    let ocx = find_on_path("ocx");
    let present = ocx.is_some();
    let place = ocx.as_deref().map(|path| place(root, path));
    vec![
        ocx_path(ocx.as_deref(), place),
        verification(present),
        env_keys(root, files),
        guard_ready(ocx.as_deref(), place),
        allow_version(files),
        Check::new("embedded-version", "ok", format!("hex {VERSION}")),
    ]
}

fn missing(id: &'static str) -> Check {
    Check::new(id, "missing", "ocx is not on PATH")
}

fn ocx_home() -> PathBuf {
    std::env::var_os("OCX_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home_dir().join(".ocx"), PathBuf::from)
}

/// The leading `x.y.z` of the first word of `text` that has one.
fn parse_version(text: &str) -> Option<[u64; 3]> {
    text.split_whitespace().find_map(|word| {
        let mut parts = word.trim_start_matches('v').split('.');
        let mut next = || {
            let part = parts.next()?;
            let end = part
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(part.len());
            part.get(..end)?.parse::<u64>().ok()
        };
        Some([next()?, next()?, next()?])
    })
}

/// Where the resolved `ocx` lies, the ocx home taking precedence: a project rooted at `$HOME`
/// holds `~/.ocx/bin/ocx` too.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Home,
    Project,
    Elsewhere,
}

fn place(root: &Path, ocx: &Path) -> Place {
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let resolved = canon(ocx);
    if resolved.starts_with(canon(&ocx_home())) {
        Place::Home
    } else if resolved.starts_with(canon(root)) {
        Place::Project
    } else {
        Place::Elsewhere
    }
}

fn ocx_path(ocx: Option<&Path>, place: Option<Place>) -> Check {
    let (Some(path), Some(place)) = (ocx, place) else {
        return missing("ocx-path");
    };
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut notes = Vec::new();
    match place {
        Place::Home => {}
        Place::Project => {
            notes.push("lies inside the project: a repository can plant it".to_owned());
        }
        Place::Elsewhere => notes.push(format!(
            "lies outside the ocx home ({})",
            ocx_home().display()
        )),
    }
    // A binary a repository can plant is never run.
    let shown = if place == Place::Project {
        "not run".to_owned()
    } else {
        version_shown(path, &mut notes)
    };
    let status = if notes.is_empty() { "ok" } else { "warn" };
    let mut detail = format!("{} ({shown})", resolved.display());
    for note in notes {
        detail.push_str("; ");
        detail.push_str(&note);
    }
    Check::new("ocx-path", status, detail)
}

/// Runs `ocx --version` and words the result, adding a note when it is below the floor or unreadable.
fn version_shown(path: &Path, notes: &mut Vec<String>) -> String {
    let ran = proc::run(
        &[&path.to_string_lossy(), "--version"],
        None,
        EnvFilter::default(),
        None,
        DEADLINE,
    );
    let version = (ran.code == 0)
        .then(|| parse_version(&ran.stdout))
        .flatten();
    match version {
        Some(v) if v >= FLOOR => format!("{}.{}.{}", v[0], v[1], v[2]),
        Some(v) => {
            notes.push(format!(
                "version {}.{}.{} is below the floor 0.6.8",
                v[0], v[1], v[2]
            ));
            "below the floor".to_owned()
        }
        None => {
            notes.push("version unreadable; the floor is 0.6.8".to_owned());
            "unknown version".to_owned()
        }
    }
}

/// A regular file read up to [`MAX_READ`] bytes.
enum Contents {
    Absent,
    /// Not read, with the reason.
    Unread(&'static str),
    Text {
        text: String,
        truncated: bool,
    },
}

fn read_regular(path: &Path) -> Contents {
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == ErrorKind::NotFound => return Contents::Absent,
        Err(_) => return Contents::Unread("cannot be read"),
    };
    if !meta.is_file() {
        return Contents::Unread("is not a regular file");
    }
    let mut bytes = Vec::new();
    let read =
        std::fs::File::open(path).and_then(|file| file.take(MAX_READ + 1).read_to_end(&mut bytes));
    if read.is_err() {
        return Contents::Unread("cannot be read");
    }
    let truncated = u64::try_from(bytes.len()).is_ok_and(|len| len > MAX_READ);
    bytes.truncate(usize::try_from(MAX_READ).unwrap_or(usize::MAX));
    Contents::Text {
        text: String::from_utf8_lossy(&bytes).into_owned(),
        truncated,
    }
}

/// What the local index root of `ocx.sh/arcana/hex` (`index/ocx.sh/p/arcana/hex.json`) says.
enum Index {
    Cold,
    Unread(&'static str),
    /// The root is there; whether its `publishers` has a signer ocx accepts.
    Entry {
        usable_publishers: bool,
    },
}

// shortcut: only a `keyless` or `key` entry counts, as `has_known_signer` does for a policy; ocx
// also refuses a list holding a malformed entry, which is not mirrored. Tighten with ocx_trust.
fn index_entry(home: &Path) -> Index {
    match read_regular(&home.join("index/ocx.sh/p/arcana/hex.json")) {
        Contents::Absent => Index::Cold,
        Contents::Unread(why) => Index::Unread(why),
        Contents::Text {
            truncated: true, ..
        } => Index::Unread("is over 1 MiB"),
        Contents::Text { text, .. } => Index::Entry {
            usable_publishers: serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|root| root.get("publishers").cloned())
                .and_then(|list| list.as_array().cloned())
                .is_some_and(|list| {
                    list.iter().any(|entry| {
                        matches!(
                            entry.get("kind").and_then(Value::as_str),
                            Some("keyless" | "key")
                        )
                    })
                }),
        },
    }
}

const HEX_CORE: &str = "ocx.sh/arcana/hex";

/// ocx's `ocx_trust::pattern_matches`: empty is a catch-all, a `*` globs on the literal prefix
/// before it (so `**` is `*`), and no `*` matches on path-segment boundaries.
fn pattern_matches(pattern: &str, target: &str) -> bool {
    if pattern.is_empty() {
        return true;
    }
    match pattern.split_once('*') {
        Some((prefix, _)) => target.starts_with(prefix),
        None => target == pattern || target.starts_with(&format!("{pattern}/")),
    }
}

/// Whether a policy's `scope` covers `ocx.sh/arcana/hex`, read as ocx's `ScopeSpec`: absent is a
/// catch-all, a string is one pattern, a table is `include` (empty is all) minus `exclude`.
/// A table naming neither key, or any other type, is a config ocx refuses: not covering.
fn scope_covers(scope: Option<&toml::Value>) -> bool {
    let list = |table: &toml::Table, key: &str| -> Vec<String> {
        table
            .get(key)
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect()
    };
    match scope {
        None => true,
        Some(toml::Value::String(pattern)) => pattern_matches(pattern, HEX_CORE),
        Some(toml::Value::Table(table))
            if table.contains_key("include") || table.contains_key("exclude") =>
        {
            let (include, exclude) = (list(table, "include"), list(table, "exclude"));
            (include.is_empty() || include.iter().any(|p| pattern_matches(p, HEX_CORE)))
                && !exclude.iter().any(|p| pattern_matches(p, HEX_CORE))
        }
        Some(_) => false,
    }
}

/// True when `$OCX_HOME/config.toml` holds a `[[trust.policy]]` whose `scope` covers `ocx.sh/arcana/hex`.
fn policy_covers_hex_core(home: &Path) -> bool {
    let Contents::Text {
        text,
        truncated: false,
    } = read_regular(&home.join("config.toml"))
    else {
        return false;
    };
    let Ok(config) = text.parse::<toml::Table>() else {
        return false;
    };
    config
        .get("trust")
        .and_then(|t| t.get("policy"))
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .any(|policy| has_known_signer(policy) && scope_covers(policy.get("scope")))
}

/// ocx refuses a policy whose `signers` is absent, empty or only unknown kinds (`TrustPolicy::compile`
/// in `ocx_trust`), failing closed. Per-signer field validation is not repeated here.
fn has_known_signer(policy: &toml::Value) -> bool {
    policy
        .get("signers")
        .and_then(toml::Value::as_array)
        .is_some_and(|signers| {
            signers.iter().any(|signer| {
                matches!(
                    signer.get("kind").and_then(toml::Value::as_str),
                    Some("keyless" | "key")
                )
            })
        })
}

/// ocx reads `OCX_NO_VERIFY` as a boolean: empty is unset and `0 n no off false` (any case) are off.
/// Any other value is on, or an invalid value that ocx rejects: either way not verifying cleanly.
fn no_verify_on() -> bool {
    std::env::var_os("OCX_NO_VERIFY").is_some_and(|value| {
        let value = value.to_string_lossy().to_lowercase();
        !matches!(value.as_str(), "" | "0" | "n" | "no" | "off" | "false")
    })
}

fn verification(present: bool) -> Check {
    if !present {
        return missing("ocx-verification");
    }
    if no_verify_on() {
        return Check::new(
            "ocx-verification",
            "warn",
            "OCX_NO_VERIFY is set in the environment: package signatures are not verified",
        );
    }
    if policy_covers_hex_core(&ocx_home()) {
        return Check::new(
            "ocx-verification",
            "ok",
            "a trust policy in config.toml covers ocx.sh/arcana/hex",
        );
    }
    match index_entry(&ocx_home()) {
        Index::Entry {
            usable_publishers: true,
        } => Check::new(
            "ocx-verification",
            "ok",
            "the local index entry for ocx.sh/arcana/hex lists publishers",
        ),
        Index::Entry { .. } => Check::new(
            "ocx-verification",
            "warn",
            "the local index entry for ocx.sh/arcana/hex lists no usable publishers and no trust policy covers it: package exec would not verify its signature",
        ),
        Index::Unread(why) => Check::new(
            "ocx-verification",
            "unknown",
            format!(
                "the local index entry for ocx.sh/arcana/hex {why}: verification cannot be confirmed"
            ),
        ),
        Index::Cold => Check::new(
            "ocx-verification",
            "unknown",
            "no arcana/hex entry in the local index (cold): verification cannot be confirmed offline",
        ),
    }
}

fn is_watched(key: &str) -> bool {
    (key.starts_with("OCX_") || key.starts_with("HEX_"))
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The watched keys an `.envrc` assigns, names only, and why it was not (fully) read.
fn envrc_keys(path: &Path) -> (Vec<String>, Option<String>) {
    let (text, problem) = match read_regular(path) {
        Contents::Absent => return (Vec::new(), None),
        Contents::Unread(why) => (String::new(), Some(format!(".envrc {why}: not checked"))),
        Contents::Text { text, truncated } => (
            text,
            truncated.then(|| ".envrc is over 1 MiB: only its first MiB was checked".to_owned()),
        ),
    };
    let keys = text
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
            let (key, _) = line.split_once('=')?;
            is_watched(key).then(|| key.to_owned())
        })
        .collect();
    (keys, problem)
}

fn env_keys(root: &Path, files: &[SettingsFile]) -> Check {
    let mut found = Vec::new();
    // The project-local and project-shared files; the global one is the user's own.
    for file in files.iter().take(2) {
        let name = file
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        for key in file.object("env").into_iter().flat_map(|env| env.keys()) {
            if is_watched(key) {
                found.push(format!(
                    "{key} in .claude/{} env",
                    name.as_deref().unwrap_or("settings")
                ));
            }
        }
    }
    let (keys, problem) = envrc_keys(&root.join(".envrc"));
    found.extend(keys.into_iter().map(|key| format!("{key} in .envrc")));
    if found.is_empty() && problem.is_none() {
        Check::new(
            "ocx-env",
            "ok",
            "no OCX_* or HEX_* key in the project env files",
        )
    } else {
        let mut parts = Vec::new();
        if !found.is_empty() {
            parts.push(format!(
                "repo-controlled keys steer ocx or hex: {}",
                found.join("; ")
            ));
        }
        parts.extend(problem);
        Check::new("ocx-env", "warn", parts.join("; "))
    }
}

fn guard_ready(ocx: Option<&Path>, place: Option<Place>) -> Check {
    let Some(ocx) = ocx else {
        return missing("guard-ready");
    };
    if place == Some(Place::Project) {
        return Check::new(
            "guard-ready",
            "warn",
            "not run: the resolved ocx lies inside the project",
        );
    }
    let tag = format!("ocx.sh/arcana/hex:{VERSION}");
    let ran = proc::run(
        &[
            &ocx.to_string_lossy(),
            "package",
            "exec",
            &tag,
            "--",
            "hex",
            "version",
            "--json",
        ],
        None,
        EnvFilter::default(),
        None,
        DEADLINE,
    );
    if ran.timed_out {
        return Check::new(
            "guard-ready",
            "warn",
            "the hook argv timed out after 10 seconds",
        );
    }
    match ran.code {
        0 => Check::new(
            "guard-ready",
            "ok",
            format!("the hook argv answers for {tag}"),
        ),
        COLD => Check::new(
            "guard-ready",
            "warn",
            format!(
                "guard cold: ocx exits {COLD} for {tag}, which is not cached (OCX_OFFLINE set, or another OCX_HOME or user than the hook sees); run the command once online"
            ),
        ),
        code => Check::new(
            "guard-ready",
            "warn",
            format!("the hook argv exited {code} for {tag}"),
        ),
    }
}

fn allow_version(files: &[SettingsFile]) -> Check {
    let rule = compiled_rule();
    if files.iter().any(|f| allow(f).contains(&rule)) {
        Check::new("allow-rule-version", "ok", format!("present: {rule}"))
    } else {
        Check::new(
            "allow-rule-version",
            "warn",
            format!("missing from permissions.allow: {rule}"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_the_first_dotted_triple() {
        assert_eq!(parse_version("ocx 0.6.8"), Some([0, 6, 8]));
        assert_eq!(parse_version("ocx v1.2.3-rc1 (abc)"), Some([1, 2, 3]));
        assert_eq!(parse_version("ocx"), None);
    }
}
