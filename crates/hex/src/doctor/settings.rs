//! The three Claude settings files `doctor` reads, the allow rule it checks and writes, and the guard probe.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::invocation;
use crate::py::{read_text, shlex_split};

/// The key grim stamps on the hook entries it manages.
pub(super) const MANAGED: &str = "com.grimoire.managed";
/// A dispatch file larger than this is not read.
const MAX_DISPATCH: u64 = 1 << 20;

/// One settings file: its path, its JSON object when it parsed, or why it did not.
#[derive(Debug)]
pub(crate) struct SettingsFile {
    pub(crate) path: PathBuf,
    pub(crate) data: Option<Map<String, Value>>,
    pub(crate) error: Option<String>,
}

impl SettingsFile {
    /// The object under `key` of the file's data.
    pub(super) fn object(&self, key: &str) -> Option<&Map<String, Value>> {
        self.data.as_ref()?.get(key)?.as_object()
    }
}

/// The user's home directory, like Python's `os.path.expanduser("~")`.
pub(super) fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map_or_else(|| PathBuf::from("~"), PathBuf::from)
}

/// The installed copy of a shipped file (`hex-loop/assets/goal-prompt.md`): the project's, else the
/// home's, under `.claude/skills/` like `doctor`'s skill probe. Existence only; no verb reads its text.
#[must_use]
pub(crate) fn installed_skill_file(root: &Path, relative: &str) -> Option<PathBuf> {
    [root.to_path_buf(), home_dir()]
        .into_iter()
        // Joined per component: a pasted `a/b` would print mixed separators on Windows.
        .map(|base| {
            relative
                .split('/')
                .fold(base.join(".claude").join("skills"), |dir, part| {
                    dir.join(part)
                })
        })
        .find(|path| path.is_file())
}

/// The project-local, project-shared and global settings files, in precedence order.
#[must_use]
pub(crate) fn settings_files(root: &Path) -> Vec<SettingsFile> {
    let paths = [
        root.join(".claude").join("settings.local.json"),
        root.join(".claude").join("settings.json"),
        home_dir().join(".claude").join("settings.json"),
    ];
    paths.into_iter().map(read_one).collect()
}

fn read_one(path: PathBuf) -> SettingsFile {
    let mut file = SettingsFile {
        path,
        data: None,
        error: None,
    };
    if file.path.is_file() {
        match read_text(&file.path)
            .map_err(|e| e.to_string())
            .and_then(|text| serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()))
        {
            Ok(Value::Object(map)) => file.data = Some(map),
            Ok(_) => file.error = Some("not a JSON object".to_owned()),
            Err(e) => file.error = Some(e),
        }
    }
    file
}

/// The legacy `Bash(cmd:*)` prefix form means the same rule as `Bash(cmd *)`.
/// Python's `$` also matches before one trailing newline, so that case is kept.
pub(super) fn legacy_form(rule: &str) -> String {
    if let Some(head) = rule.strip_suffix(":*)") {
        return format!("{head} *)");
    }
    match rule.strip_suffix(":*)\n") {
        Some(head) => format!("{head} *)\n"),
        None => rule.to_owned(),
    }
}

/// The string entries of a settings object's `permissions.allow`, legacy form normalised.
pub(super) fn allow_of(data: &Map<String, Value>) -> Vec<String> {
    data.get("permissions")
        .and_then(Value::as_object)
        .and_then(|p| p.get("allow"))
        .and_then(Value::as_array)
        .map_or_default(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(legacy_form)
                .collect()
        })
}

/// The normalised allow entries of one settings file.
#[must_use]
pub(crate) fn allow(file: &SettingsFile) -> Vec<String> {
    file.data.as_ref().map_or_default(allow_of)
}

/// The rule the checks look for: the self-invocation in force (`HEX_INVOCATION` in a debug build).
#[must_use]
pub(crate) fn allow_rule() -> String {
    format!("Bash({} *)", invocation::prefix())
}

/// The rule `--fix` writes: always the compiled invocation.
pub(super) fn compiled_rule() -> String {
    format!("Bash({} *)", invocation::COMPILED)
}

/// The armed or unknown answer of the guard probe.
#[derive(Debug)]
pub(crate) struct Guard {
    pub(crate) armed: bool,
    pub(crate) scope: Option<&'static str>,
    pub(crate) detail: String,
}

/// Every grim dispatcher hook of one settings file, whichever event holds it.
fn managed_hooks(file: &SettingsFile) -> Vec<&Map<String, Value>> {
    let Some(hooks) = file.object("hooks") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for group in hooks.values().filter_map(Value::as_array).flatten() {
        let Some(group) = group.as_object() else {
            continue;
        };
        let managed = |m: &Map<String, Value>| {
            m.get(MANAGED).and_then(Value::as_str) == Some("hook-dispatcher")
        };
        let inner = group.get("hooks").and_then(Value::as_array);
        for hook in inner.into_iter().flatten().filter_map(Value::as_object) {
            if managed(hook) || managed(group) {
                out.push(hook);
            }
        }
    }
    out
}

/// True when `dispatch.json` at `path` lists `hex-guard` among the hooks of root `token`.
fn dispatch_arms(path: &Path, token: &str) -> bool {
    if std::fs::metadata(path).map_or(true, |m| m.len() > MAX_DISPATCH) {
        return false;
    }
    let Ok(Ok(value)) = read_text(path).map(|t| serde_json::from_str::<Value>(&t)) else {
        return false;
    };
    value
        .get("roots")
        .and_then(|roots| roots.get(token))
        .and_then(|root| root.get("hooks"))
        .and_then(Value::as_array)
        .is_some_and(|hooks| {
            hooks.iter().any(|h| {
                h.is_object() && h.get("artifact").and_then(Value::as_str) == Some("hex-guard")
            })
        })
}

/// Whether hex-guard is armed through grim's dispatcher in the project or global settings.
/// `files` is the output of [`settings_files`].
#[must_use]
pub(crate) fn guard_probe(files: &[SettingsFile]) -> Guard {
    let scopes = [("project", files.first()), ("global", files.get(2))];
    for (scope, file) in scopes.into_iter().filter_map(|(s, f)| Some((s, f?))) {
        for hook in managed_hooks(file) {
            let parts = hook
                .get("command")
                .and_then(Value::as_str)
                .and_then(|cmd| shlex_split(cmd).ok())
                .unwrap_or_default();
            let (Some(first), Some(token)) =
                (parts.first(), parts.last().filter(|_| parts.len() >= 4))
            else {
                continue;
            };
            let program = Path::new(first);
            let named = program
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("grim-hook"));
            if !named {
                continue;
            }
            let dispatch = program
                .parent()
                .unwrap_or(Path::new(""))
                .join("dispatch.json");
            if dispatch_arms(&dispatch, token) {
                return Guard {
                    armed: true,
                    scope: Some(scope),
                    detail: format!(
                        "hex-guard is armed through grim's dispatcher ({scope} scope, {})",
                        file.path.display()
                    ),
                };
            }
        }
    }
    Guard {
        armed: false,
        scope: None,
        detail: "no grim dispatcher entry with hex-guard in the project or global Claude settings; grim's other clients and scopes cannot be read from here".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_legacy_colon_form_reads_as_the_space_form() {
        assert_eq!(legacy_form("Bash(ls:*)"), "Bash(ls *)");
        assert_eq!(legacy_form("Bash(ls:*)\n"), "Bash(ls *)\n");
        assert_eq!(legacy_form("Bash(ls *)"), "Bash(ls *)");
        assert_eq!(legacy_form("Bash(ls:*) x"), "Bash(ls:*) x");
    }
}
