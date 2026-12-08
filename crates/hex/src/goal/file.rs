//! The goal file and the files `goal` keeps beside the git directory.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::fsutil;
use crate::git;
use crate::py::{is_py_space, py_split, py_strip, re, read_text, repr, resolve};
use crate::report::Refusal;
use crate::state::memory::section;

/// CI configuration the loop may not edit unless the human unprotects it.
pub(super) const CI_PATHS: &[&str] = &[
    ".github/workflows/",
    ".gitlab-ci.yml",
    ".gitlab/ci/",
    ".circleci/",
    ".travis.yml",
    "azure-pipelines.yml",
    ".azure-pipelines/",
    "Jenkinsfile",
    ".buildkite/",
    "bitbucket-pipelines.yml",
    ".drone.yml",
    ".woodpecker.yml",
    ".woodpecker/",
    ".forgejo/workflows/",
    ".gitea/workflows/",
    "appveyor.yml",
    ".appveyor.yml",
    ".cirrus.yml",
];

const CONTROL_GRANT: &str = "a grant holds a control character or a newline";

/// A goal file inside the worktree: the worktree top, its repo-relative path, its text.
pub(super) struct GoalFile {
    pub(super) top: PathBuf,
    pub(super) rel: String,
    pub(super) text: String,
}

/// True when `text` holds a control character (below space, or DEL).
pub(super) fn ctl(text: &str) -> bool {
    text.chars().any(|c| c < ' ' || c == '\u{7f}')
}

/// True when a protected or unprotected entry is not a safe repo-relative path.
pub(super) fn bad_entry(entry: &str) -> bool {
    let mut chars = entry.chars();
    let drive =
        matches!((chars.next(), chars.next()), (Some(a), Some(':')) if a.is_ascii_alphabetic());
    entry.starts_with(['/', '\\'])
        || drive
        || entry.contains('"')
        || ctl(entry)
        || entry.split(['/', '\\']).any(|part| part == "..")
}

/// The `## Definition of done` lines of a goal file.
pub(super) fn dod(text: &str) -> Vec<&str> {
    section(text, "Definition of done").0
}

fn is_checkbox(line: &str) -> bool {
    ["- [ ]", "- [x]", "- [X]"]
        .iter()
        .any(|prefix| line.starts_with(prefix))
}

/// Loads `goal` (resolved against the working directory) as a goal file of the worktree of `root`.
pub(super) fn load(root: &Path, goal: &str) -> Result<GoalFile, Refusal> {
    let Some(top) = git::toplevel(root) else {
        return Err(Refusal::new(
            format!("{} is not inside a git repository", root.display()),
            format!("run {} inside the repository", crate::invocation::prefix()),
        ));
    };
    let cwd = std::env::current_dir().unwrap_or_default();
    let path = resolve(&cwd.join(goal));
    let top = resolve(&top);
    let rel = path.strip_prefix(&top).ok().map(|inner| {
        inner
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/")
    });
    let text = rel
        .as_deref()
        .filter(|r| !r.contains('"') && !ctl(r) && path.is_file())
        .and_then(|_| read_text(&path).ok())
        .unwrap_or_default();
    match rel {
        Some(rel) if dod(&text).into_iter().any(is_checkbox) => Ok(GoalFile { top, rel, text }),
        _ => Err(Refusal::new(
            format!("{goal} is not a goal file in this repository"),
            "name a goal file under the repository with a `## Definition of done` checklist",
        )),
    }
}

/// Refuses a grant, local grant or stop text that is not one line of plain text.
pub(super) fn check_grants<'a>(texts: impl IntoIterator<Item = &'a String>) -> Result<(), Refusal> {
    if texts.into_iter().any(|t| ctl(t)) {
        return Err(Refusal::new(
            CONTROL_GRANT,
            "pass each grant as one line of plain text",
        ));
    }
    Ok(())
}

/// Refuses an `--unprotect` path that is empty, unsafe or holds white space.
pub(super) fn check_unprotect(paths: &[String]) -> Result<(), Refusal> {
    if paths
        .iter()
        .any(|u| bad_entry(u) || u.is_empty() || u.chars().any(is_py_space))
    {
        return Err(Refusal::new(
            "an --unprotect path is not a safe repo-relative path",
            "pass the CI configuration path",
        ));
    }
    Ok(())
}

/// `<git common dir>/hex`, where the session and the recorded needs live.
pub(super) fn hex_dir(top: &Path) -> Result<PathBuf, Refusal> {
    let out = git::run(
        top,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    );
    let dir = py_strip(&out.stdout);
    if !out.success() || dir.is_empty() {
        return Err(Refusal::new(
            "cannot find the git common directory",
            "use git 2.31 or newer",
        ));
    }
    Ok(PathBuf::from(dir).join("hex"))
}

/// Python's `json.dumps(value, indent=2)`: non-ASCII escaped as UTF-16 units.
pub(super) fn dumps(value: &Value) -> String {
    crate::py::json_dumps(value, Some(2))
}

/// Writes `value` as [`dumps`] plus a newline, atomically.
pub(super) fn write_json(path: &Path, value: &Value) -> Result<(), Refusal> {
    let mut text = dumps(value);
    text.push('\n');
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)
        .and_then(|()| fsutil::atomic_replace(path, text.as_bytes()))
        .map_err(|e| write_failed(&e))
}

/// The refusal of a failed write.
pub(super) fn write_failed(error: &std::io::Error) -> Refusal {
    Refusal::new(
        format!("cannot write: {error}"),
        "check the permissions of the git directory and the goal file",
    )
}

/// The UTC minute stamp `YYYY-MM-DDTHH:MMZ`.
pub(super) fn stamp() -> String {
    jiff::Timestamp::now()
        .strftime("%Y-%m-%dT%H:%MZ")
        .to_string()
}

/// The first line-initial `<name>: <value>` header of a goal file.
pub(super) fn header(text: &str, name: &str) -> Option<String> {
    re(&format!(
        r"(?m)^{}:[ \t]+(.*\S)[ \t]*$",
        regex::escape(name)
    ))
    .captures(text)
    .map(|c| c[1].to_owned())
}

/// `rel` as a literal git pathspec.
pub(super) fn lit(rel: &str) -> String {
    format!(":(literal){rel}")
}

/// The open boxes of the Definition of done (a DONE-block-only item is not one).
pub(super) fn open_items(text: &str) -> usize {
    dod(text)
        .iter()
        .filter(|l| l.starts_with("- [ ]") && !l.contains("(DONE block only)"))
        .count()
}

/// sha256 of the Definition of done with every tick undone and `Checked:` lines dropped.
pub(super) fn dod_hash(text: &str) -> String {
    let mut lines: Vec<String> = dod(text)
        .into_iter()
        .filter(|l| !l.starts_with("Checked: "))
        .map(
            |l| match l.strip_prefix("- [x]").or(l.strip_prefix("- [X]")) {
                Some(rest) => format!("- [ ]{rest}"),
                None => l.to_owned(),
            },
        )
        .collect();
    // A `Checked:` line leaves its blank separator behind.
    while lines.last().is_some_and(|l| py_strip(l).is_empty()) {
        lines.pop();
    }
    Sha256::digest(lines.join("\n").as_bytes())
        .iter()
        .fold(String::new(), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

static DATE_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(\d{4}-\d{2}-\d{2})(?:T(\d{2}:\d{2})Z?)?$"));

/// The instant a goal-template `Deadline:` names: `YYYY-MM-DD` is the end of that
/// day in UTC, `YYYY-MM-DDTHH:MMZ` that minute. `None` for any other text.
fn template_deadline(value: &str) -> Option<jiff::Timestamp> {
    let c = DATE_RE.captures(value)?;
    match c.get(2) {
        Some(time) => format!("{}T{}", &c[1], time.as_str())
            .parse::<jiff::civil::DateTime>()
            .ok(),
        None => c[1]
            .parse::<jiff::civil::Date>()
            .ok()
            .filter(|d| d.year() >= 1)
            .and_then(|d| d.tomorrow().ok())
            .map(|d| d.at(0, 0, 0, 0)),
    }
    .and_then(|dt| jiff::tz::TimeZone::UTC.to_timestamp(dt).ok())
}

/// The instant a `Deadline:` value names: the two goal-template forms of
/// [`template_deadline`], or a full RFC 3339 timestamp. `None` for any other text.
pub(crate) fn deadline_at(value: &str) -> Option<jiff::Timestamp> {
    template_deadline(value).or_else(|| value.parse().ok())
}

/// `(passed, parsed)` of a `Deadline:` value at `now`. Only the template forms
/// parse here: a full RFC 3339 value prints as `(unparsed)`, as the Python spine does.
fn parse_deadline(value: Option<&str>, now: jiff::Timestamp) -> (bool, bool) {
    match value.and_then(template_deadline) {
        Some(at) => (now >= at, true),
        None => (false, false),
    }
}

/// A goal file's `Budget:` and `Deadline:` and whether the deadline has passed or parsed.
pub(super) struct Limits {
    pub(super) budget: Option<String>,
    pub(super) deadline: Option<String>,
    pub(super) passed: bool,
    pub(super) parsed: bool,
}

impl Limits {
    pub(super) fn of(text: &str) -> Self {
        let deadline = header(text, "Deadline");
        let (over, known) = parse_deadline(deadline.as_deref(), jiff::Timestamp::now());
        Self {
            budget: header(text, "Budget"),
            deadline,
            passed: over,
            parsed: known,
        }
    }

    /// The `budget`, `deadline` and `spend` text lines; `spend` is the unmeasured
    /// line unless a report supplies its own.
    pub(super) fn tail(&self, spend: Option<String>) -> Vec<String> {
        let mut deadline = self.deadline.clone().unwrap_or_default();
        if deadline.is_empty() {
            "none".clone_into(&mut deadline);
        } else if !self.parsed {
            deadline.push_str(" (unparsed)");
        } else if self.passed {
            deadline.push_str(" (passed)");
        }
        vec![
            format!(
                "budget: {}",
                self.budget
                    .as_deref()
                    .filter(|b| !b.is_empty())
                    .unwrap_or("none")
            ),
            format!("deadline: {deadline}"),
            spend.unwrap_or_else(|| "spend: not measured by the spine".to_owned()),
        ]
    }
}

/// The protected entries, those dropped for holding the goal file, and the CI defaults unprotected.
pub(super) type ProtectedSet = (Vec<String>, Vec<String>, Vec<String>);

/// The protected set of a loop: existing CI configuration plus the goal file's `Protected:` entries.
pub(super) fn protected_set(
    top: &Path,
    goal_rel: &str,
    text: &str,
    unprotect: &[String],
) -> Result<ProtectedSet, Refusal> {
    let ci: Vec<&str> = CI_PATHS
        .iter()
        .copied()
        .filter(|e| top.join(e.trim_end_matches('/')).exists())
        .collect();
    let mut own: Vec<String> = Vec::new();
    for raw in py_split(
        &header(text, "Protected")
            .unwrap_or_default()
            .replace(',', " "),
    ) {
        let e = raw.trim_matches('`');
        if e.is_empty() {
            continue;
        }
        if bad_entry(e) {
            return Err(Refusal::new(
                format!(
                    "protected entry {} is not a safe repo-relative path",
                    repr(e)
                ),
                "use repo-relative paths without `..`, quotes or control characters",
            ));
        }
        own.push(e.to_owned());
    }
    let mut removed: BTreeSet<&str> = BTreeSet::new();
    for u in unprotect {
        let hit: Vec<&str> = ci
            .iter()
            .copied()
            .filter(|e| {
                u == e || u == e.trim_end_matches('/') || (e.ends_with('/') && u.starts_with(e))
            })
            .collect();
        if bad_entry(u) || hit.is_empty() || hit.iter().any(|e| own.iter().any(|o| o == e)) {
            return Err(Refusal::new(
                format!(
                    "--unprotect {} matches no CI default entry the goal file leaves unnamed",
                    repr(u)
                ),
                "unprotect only CI configuration paths, never a Protected: entry",
            ));
        }
        removed.extend(hit);
    }
    let entries: BTreeSet<String> = ci
        .iter()
        .filter(|e| !removed.contains(*e))
        .map(|e| (*e).to_owned())
        .chain(own)
        .collect();
    let holds =
        |e: &String| e == goal_rel || (e.ends_with('/') && goal_rel.starts_with(e.as_str()));
    let dropped: Vec<String> = entries.iter().filter(|e| holds(e)).cloned().collect();
    let kept = entries.into_iter().filter(|e| !holds(e)).collect();
    Ok((
        kept,
        dropped,
        removed.into_iter().map(str::to_owned).collect(),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn dumps_escapes_del_and_prints_floats_like_python() {
        let text = dumps(&json!({"s": "\u{7f}\u{e9}", "f": [1.0, 1e-7]}));
        assert_eq!(
            text,
            "{\n  \"s\": \"\\u007f\\u00e9\",\n  \"f\": [\n    1.0,\n    1e-07\n  ]\n}"
        );
    }

    #[test]
    fn a_deadline_reads_in_both_template_forms_and_as_rfc_3339() {
        let at = |v: &str| deadline_at(v).map(|t| t.to_string());
        assert_eq!(at("2026-12-05"), Some("2026-12-06T00:00:00Z".to_owned()));
        assert_eq!(
            at("2026-12-05T10:30Z"),
            Some("2026-12-05T10:30:00Z".to_owned())
        );
        assert_eq!(
            at("2026-12-05T10:30"),
            Some("2026-12-05T10:30:00Z".to_owned())
        );
        assert_eq!(
            at("2026-12-05T10:30:15+02:00"),
            Some("2026-12-05T08:30:15Z".to_owned())
        );
        assert_eq!(at("soon"), None);
        assert_eq!(at("2026-13-45"), None);
    }

    #[test]
    fn the_status_deadline_reads_only_the_two_template_forms() {
        let now: jiff::Timestamp = "2030-01-01T00:00:00Z".parse().expect("a timestamp");
        for value in ["2026-12-05T10:30:15Z", "2026-12-05T10:30:15+02:00"] {
            assert!(deadline_at(value).is_some(), "{value}");
            assert_eq!(parse_deadline(Some(value), now), (false, false), "{value}");
        }
        for value in ["2026-12-05", "2026-12-05T10:30Z"] {
            assert_eq!(parse_deadline(Some(value), now), (true, true), "{value}");
        }
    }

    #[test]
    fn a_date_only_deadline_passes_only_after_its_day() {
        let now = |v: &str| v.parse::<jiff::Timestamp>().expect("a timestamp");
        let day = Some("2026-12-05");
        assert_eq!(
            parse_deadline(day, now("2026-12-05T23:59:59Z")),
            (false, true)
        );
        assert_eq!(
            parse_deadline(day, now("2026-12-06T00:00:00Z")),
            (true, true)
        );
        assert_eq!(
            parse_deadline(Some("soon"), now("2026-12-06T00:00:00Z")),
            (false, false)
        );
    }
}
