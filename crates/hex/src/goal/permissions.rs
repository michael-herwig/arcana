//! The `## Permissions` section of a goal file: what the run may do without asking.
//!
//! `goal render` prints it beside the paste and records it; `goal start` snapshots
//! only recorded lines, so an edit made after the print grants nothing.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::file::{self, CI_PATHS, GoalFile};
use super::session::{Session, is_one};
use crate::embedded;
use crate::gate_daemon::pair::terminal::invisible;
use crate::py::{is_py_space, py_split, re};
use crate::queue::class::default_doors;
use crate::report::Refusal;
use crate::state::memory::section;

/// The keys that name no path rule: the finalize acts, issues, and the owner's own words.
const KEYS: [&str; 7] = [
    "force-push",
    "pr",
    "ready",
    "dispatch",
    "issues",
    "owner",
    "local",
];

static COMMENT_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)<!--.*?(?:-->|\z)"));

/// The bullets under `Allowed:` and under `Stops for the owner:`, one line each.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Permissions {
    allowed: Vec<String>,
    stops: Vec<String>,
    /// A line of the section under neither label: it grants nothing, and `check` refuses it.
    stray: Option<String>,
}

/// The `` `key`: `` an `Allowed:` line starts with.
fn key(line: &str) -> Option<&str> {
    let (key, tail) = line.strip_prefix('`')?.split_once('`')?;
    tail.starts_with(':').then_some(key)
}

/// The CI default entry `key` names. A path inside an entry names none: only the whole entry
/// can be freed, and the owner must see that.
fn ci_entry(key: &str) -> Option<&'static str> {
    CI_PATHS
        .iter()
        .copied()
        .find(|e| key.trim_end_matches('/') == e.trim_end_matches('/'))
}

/// The rule names of the door snapshot over the project's `globs`.
fn door_rules(globs: &[String]) -> BTreeSet<String> {
    default_doors(globs)
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|rule| rule["rule"].as_str().map(str::to_owned))
        .collect()
}

impl Permissions {
    /// The section of a goal file's `text`; empty when it has none. HTML comments never count,
    /// because a rendered view hides them from the owner.
    pub(super) fn of(text: &str) -> Self {
        let shown = COMMENT_RE.replace_all(text, "");
        let mut out = Self::default();
        let mut allowed = None;
        for line in section(&shown, "Permissions").0 {
            let words = py_split(line).collect::<Vec<_>>().join(" ");
            match words.as_str() {
                "" => continue,
                "Allowed:" => {
                    allowed = Some(true);
                    continue;
                }
                "Stops for the owner:" => {
                    allowed = Some(false);
                    continue;
                }
                _ => {}
            }
            let list = match allowed {
                Some(true) => &mut out.allowed,
                Some(false) => &mut out.stops,
                None => {
                    out.stray.get_or_insert(words);
                    continue;
                }
            };
            if line.starts_with("- ") {
                list.push(words.trim_start_matches('-').trim_start().to_owned());
            } else if let (true, Some(last)) = (line.starts_with(is_py_space), list.last_mut()) {
                last.push(' ');
                last.push_str(&words);
            } else {
                out.stray.get_or_insert(words);
            }
        }
        out
    }

    /// The set the goal template ships, which needs no word of the owner.
    pub(super) fn shipped() -> Self {
        Self::of(embedded::get(embedded::GOAL_TEMPLATE).unwrap_or_default())
    }

    /// Refuses a line the owner could misread or the run could not honour.
    pub(super) fn check(&self, g: &GoalFile, globs: &[String]) -> Result<(), Refusal> {
        let rules = door_rules(globs);
        let hidden = |line: &String| line.chars().any(|c| c.is_control() || invisible(c));
        if self
            .allowed
            .iter()
            .chain(&self.stops)
            .chain(&self.stray)
            .any(hidden)
        {
            return Err(Refusal::new(
                format!("§ Permissions of {} holds an invisible character", g.rel),
                "retype that line as plain text",
            ));
        }
        if let Some(stray) = &self.stray {
            return Err(Refusal::new(
                format!(
                    "§ Permissions of {} holds a line that is no list item: {stray}",
                    g.rel
                ),
                "write it as a `- ` line under `Allowed:` or `Stops for the owner:`, or delete it",
            ));
        }
        let known = |line: &String| {
            key(line)
                .is_some_and(|k| KEYS.contains(&k) || rules.contains(k) || ci_entry(k).is_some())
        };
        if let Some(line) = self.allowed.iter().find(|line| !known(line)) {
            return Err(Refusal::new(
                format!(
                    "§ Permissions of {} allows an act hex does not know: {line}",
                    g.rel
                ),
                format!(
                    "start the line with `<key>`: where the key is one of {}, {}, or a whole CI entry such as `.github/workflows/`",
                    KEYS.join(", "),
                    rules.into_iter().collect::<Vec<_>>().join(", ")
                ),
            ));
        }
        Ok(())
    }

    /// The CI entries of `top` the run may change. One that does not exist is unprotected anyway.
    pub(super) fn ci(&self, top: &Path) -> Vec<String> {
        self.keys()
            .filter_map(ci_entry)
            .filter(|e| top.join(e.trim_end_matches('/')).exists())
            .map(str::to_owned)
            .collect()
    }

    /// The one-way rules that need no decision.
    pub(super) fn doors(&self, globs: &[String]) -> BTreeSet<String> {
        let rules = door_rules(globs);
        self.keys()
            .filter(|k| rules.contains(*k))
            .map(str::to_owned)
            .collect()
    }

    fn keys(&self) -> impl Iterator<Item = &str> {
        self.allowed.iter().filter_map(|line| key(line))
    }

    /// What the run gets when `approved` was approved, and the lines it does not get.
    pub(super) fn within(&self, approved: &Self) -> (Self, Vec<String>) {
        let (allowed, ignored) = self
            .allowed
            .iter()
            .cloned()
            .partition(|line| approved.allowed.contains(line));
        // A stop deleted after the print stays a stop: dropping it would widen the run.
        let mut stops = approved.stops.clone();
        stops.extend(
            self.stops
                .iter()
                .filter(|s| !approved.stops.contains(s))
                .cloned(),
        );
        let stray = None;
        (
            Self {
                allowed,
                stops,
                stray,
            },
            ignored,
        )
    }

    /// The one line that tells the owner what the paste approves. Lines that differ from the
    /// shipped set keep their key and are set apart, so a widened file shows.
    pub(super) fn line(&self) -> String {
        let shipped = Self::shipped();
        let (usual, changed): (Vec<&String>, Vec<&String>) = self
            .allowed
            .iter()
            .partition(|l| shipped.allowed.contains(l));
        let usual: Vec<&str> = usual
            .into_iter()
            .map(|l| l.split_once(": ").map_or(l.as_str(), |(_, text)| text))
            .collect();
        // The queue and the guard read the key alone, so words that narrow a path key do nothing.
        let changed: Vec<String> = changed
            .into_iter()
            .map(|l| match key(l) {
                Some(k) if !KEYS.contains(&k) => format!("{l} (all files of `{k}`)"),
                _ => l.clone(),
            })
            .collect();
        let mut parts = Vec::new();
        if !usual.is_empty() {
            parts.push(usual.join("; "));
        }
        if !changed.is_empty() {
            parts.push(format!("changed from the default: {}", changed.join("; ")));
        }
        if parts.is_empty() {
            parts.push("local work only".to_owned());
        }
        let stops = if self.stops.is_empty() {
            &shipped.stops
        } else {
            &self.stops
        };
        parts.push(format!("stops for you: {}", stops.join("; ")));
        format!("permissions: {}", parts.join(" · "))
    }

    fn to_json(&self) -> Value {
        json!({"allowed": self.allowed, "stops": self.stops})
    }

    fn from_json(value: Option<&Value>) -> Option<Self> {
        let list = |name: &str| -> Option<Vec<String>> {
            value?
                .get(name)?
                .as_array()?
                .iter()
                .map(|v| v.as_str().map(str::to_owned))
                .collect()
        };
        Some(Self {
            allowed: list("allowed")?,
            stops: list("stops")?,
            stray: None,
        })
    }

    /// Writes the snapshot into a session object.
    pub(super) fn store(&self, s: &mut Session) {
        s.insert("permissions".to_owned(), self.to_json());
    }

    /// Records what `goal render` showed the owner for `g`, beside the prints of other goals.
    pub(super) fn record(&self, g: &GoalFile) -> Result<(), Refusal> {
        let path = printed_path(&g.top)?;
        let mut goals = printed(&path);
        goals.insert(
            g.rel.clone(),
            json!({"at": file::stamp(), "permissions": self.to_json()}),
        );
        file::write_json(&path, &json!({"v": 1, "goals": goals}))
    }

    /// What the owner approved for `g`: the snapshot of its live session, else the last print,
    /// else the shipped set. A print alone never widens a running loop: `renew`, which the
    /// pasted prompt carries, puts the print first.
    pub(super) fn approved(
        g: &GoalFile,
        live: Option<&Session>,
        renew: bool,
    ) -> Result<Self, Refusal> {
        let running = live
            .filter(|_| !renew)
            .and_then(|s| Self::from_json(s.get("permissions")));
        if let Some(running) = running {
            return Ok(running);
        }
        let goals = printed(&printed_path(&g.top)?);
        let print = goals.get(&g.rel).and_then(|d| d.get("permissions"));
        Ok(Self::from_json(print).unwrap_or_else(Self::shipped))
    }
}

fn printed_path(top: &Path) -> Result<PathBuf, Refusal> {
    Ok(file::hex_dir(top)?.join("goal-printed.json"))
}

/// The recorded prints by goal file. A file that does not read counts as none, which grants
/// nothing beyond the shipped set.
fn printed(path: &Path) -> Map<String, Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .filter(|d| is_one(d.get("v")))
        .and_then(|d| d.get("goals").and_then(Value::as_object).cloned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(body: &str) -> Permissions {
        Permissions::of(&format!(
            "# Goal\n\n## Permissions\n\n{body}\n\n## Rules\n\n- `issues`: no\n"
        ))
    }

    #[test]
    fn the_shipped_set_is_the_finalize_acts() {
        let shipped = Permissions::shipped();
        let keys: Vec<&str> = shipped.keys().collect();
        assert_eq!(keys, ["force-push", "pr", "ready", "dispatch"]);
        assert_eq!(shipped.stops.len(), 2);
        assert_eq!(shipped.stray, None);
        assert!(shipped.doors(&[]).is_empty(), "no one-way door is open");
        assert!(
            !shipped.keys().any(|k| ci_entry(k).is_some()),
            "CI stays protected"
        );
    }

    #[test]
    fn bullets_land_under_their_label_and_wrapped_lines_join() {
        let p =
            of("Allowed:\n\n- `pr`: open\n  the PR\n\nStops for the owner:\n\n- merge\n  and tag");
        assert_eq!(p.allowed, ["`pr`: open the PR"]);
        assert_eq!(p.stops, ["merge and tag"]);
    }

    #[test]
    fn a_comment_or_another_section_is_no_permission() {
        let p = of(
            "Allowed:\n\n<!--\n- `dep.lock`: hidden\n-->\n- `pr`: a <!-- - `issues`: b -->\n<!-- open\n- `ready`: c",
        );
        assert_eq!(p.allowed, ["`pr`: a"]);
        assert_eq!(
            Permissions::of("# Goal\n\n- `pr`: a\n"),
            Permissions::default()
        );
    }

    #[test]
    fn a_line_that_is_no_bullet_is_kept_as_stray() {
        assert_eq!(of("Allowed: `pr`").stray.as_deref(), Some("Allowed: `pr`"));
        assert_eq!(of("Allowed:\n\nmerge").stray.as_deref(), Some("merge"));
    }

    #[test]
    fn only_a_whole_ci_entry_is_a_ci_key() {
        for ok in [".github/workflows", ".github/workflows/", "Jenkinsfile"] {
            assert!(ci_entry(ok).is_some(), "{ok}");
        }
        for bad in ["", "src/", ".github", ".github/workflows/ci.yml"] {
            assert!(ci_entry(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_line_shows_the_whole_reach_of_a_path_key() {
        let line = of("Allowed:\n\n- `dep.lock`: only Cargo.lock\n- `pr`: only a draft").line();
        assert!(
            line.starts_with("permissions: changed from the default: `dep.lock`: only Cargo.lock (all files of `dep.lock`); `pr`: only a draft · stops for you: "),
            "{line}"
        );
        assert!(
            of("Allowed:")
                .line()
                .starts_with("permissions: local work only · ")
        );
    }

    #[test]
    fn an_unapproved_line_is_ignored_and_a_dropped_stop_stays() {
        let approved = of("Allowed:\n\n- `pr`: a\n\nStops for the owner:\n\n- merge");
        let edited = of("Allowed:\n\n- `pr`: a\n- `dep.lock`: b\n\nStops for the owner:\n\n- tag");
        let (granted, ignored) = edited.within(&approved);
        assert_eq!(granted.allowed, ["`pr`: a"]);
        assert_eq!(granted.stops, ["merge", "tag"]);
        assert_eq!(ignored, ["`dep.lock`: b"]);
    }
}
