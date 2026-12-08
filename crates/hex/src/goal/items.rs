//! The permission items `goal needs` lists: what the paste grants and what the client must allow.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Map, Value, json};

use super::Flags;
use super::file::{CI_PATHS, GoalFile, dod};
use crate::config::doors::MalformedDoors;
use crate::doctor::fix::driver_source;
use crate::doctor::settings::{self, SettingsFile};
use crate::doctor::{allow_rule, guard_probe};
use crate::queue::class::default_doors;
use crate::state::memory::section;

/// The one settings file `--apply` writes.
pub(super) const SETTINGS_LOCAL: &str = ".claude/settings.local.json";
const GIT_RULES: [&str; 2] = ["Bash(git add *)", "Bash(git commit *)"];
const DRIVER_RULE: &str = "Workflow(hex-drive)";
const UNATTENDED_MODES: [&str; 3] = ["bypassPermissions", "auto", "dontAsk"];
const ATTENDED_MODES: [&str; 3] = ["default", "acceptEdits", "plan"];
const CI_RISK: &str = "the done check reads CI, so a loop that edits CI can make itself pass";
/// The finalize acts: id, what the item offers, the risk it names.
const ACTS: [(&str, &str, &str); 4] = [
    (
        "force-push",
        "Force-push with lease to the one feature branch.",
        "rewrites the remote history of that one branch; the lease refuses a branch that moved",
    ),
    (
        "pr",
        "Create or update the one pull request of that branch.",
        "publishes the branch for others to see",
    ),
    (
        "ready",
        "Flip that pull request from draft to ready.",
        "asks reviewers in and starts the ready-only checks",
    ),
    (
        "dispatch",
        "Dispatch the documented release-grade workflows.",
        "spends CI minutes on a deep verification run",
    ),
];

/// The keys an item holds beyond the eight every item has.
pub(super) enum Extra {
    Nothing,
    Text(String),
    Ci {
        need: &'static str,
        path: String,
    },
    Client {
        rules: Vec<String>,
        stop: Option<&'static str>,
    },
}

/// One permission item.
pub(super) struct Item {
    pub(super) id: String,
    pub(super) group: &'static str,
    pub(super) label: String,
    pub(super) state: &'static str,
    pub(super) how: String,
    pub(super) risk: &'static str,
    pub(super) ask: bool,
    pub(super) recommended: bool,
    pub(super) extra: Extra,
}

impl Item {
    fn grant(
        id: String,
        label: String,
        state: &'static str,
        how: String,
        risk: &'static str,
    ) -> Self {
        Self {
            id,
            group: "grants",
            label,
            state,
            how,
            risk,
            ask: true,
            recommended: true,
            extra: Extra::Nothing,
        }
    }

    /// The rules `--apply` can write for this item.
    pub(super) fn rules(&self) -> &[String] {
        match &self.extra {
            Extra::Client { rules, .. } => rules,
            _ => &[],
        }
    }

    /// What the paste says when the human leaves this client item ungranted.
    pub(super) fn stop(&self) -> Option<&'static str> {
        match &self.extra {
            Extra::Client { stop, .. } => *stop,
            _ => None,
        }
    }

    /// The text of a local or words grant.
    pub(super) fn text(&self) -> &str {
        match &self.extra {
            Extra::Text(text) => text,
            _ => "",
        }
    }

    /// True for a client environment setting, which no answer selects or records.
    pub(super) fn is_env(&self) -> bool {
        self.id.starts_with("env:")
    }

    /// The CI path of a `ci:` item.
    pub(super) fn path(&self) -> &str {
        match &self.extra {
            Extra::Ci { path, .. } => path,
            _ => "",
        }
    }

    /// The item as the envelope prints it.
    pub(super) fn to_json(&self) -> Value {
        let mut map = Map::new();
        for (key, value) in [
            ("id", json!(self.id)),
            ("group", json!(self.group)),
            ("label", json!(self.label)),
            ("state", json!(self.state)),
            ("how", json!(self.how)),
            ("risk", json!(self.risk)),
            ("ask", json!(self.ask)),
            ("recommended", json!(self.recommended)),
        ] {
            map.insert(key.to_owned(), value);
        }
        match &self.extra {
            Extra::Nothing => {}
            Extra::Text(text) => {
                map.insert("text".to_owned(), json!(text));
            }
            Extra::Ci { need, path } => {
                map.insert("need".to_owned(), json!(need));
                map.insert("path".to_owned(), json!(path));
            }
            Extra::Client { rules, stop } => {
                map.insert("rules".to_owned(), json!(rules));
                map.insert("stop".to_owned(), json!(stop));
            }
        }
        Value::Object(map)
    }
}

/// The grants the paste would carry: acts, issues, local hints, the human's words, CI paths.
pub(super) fn grant_items(
    g: &GoalFile,
    f: &Flags<'_>,
    held: &BTreeSet<&str>,
    ci_editable: bool,
) -> Vec<Item> {
    let mut out = Vec::new();
    for (act, label, risk) in ACTS {
        let on = !held.contains(act);
        let mut item = Item::grant(
            format!("act:{act}"),
            label.to_owned(),
            if on { "granted" } else { "withheld" },
            format!("carried by the paste; withheld with render --withhold {act}"),
            risk,
        );
        item.ask = on;
        item.recommended = on;
        out.push(item);
    }
    let mut issues = Item::grant(
        "issues".to_owned(),
        "Open issues on this repository for deferrals and follow-ups.".to_owned(),
        if f.issues { "granted" } else { "withheld" },
        "render --issues (the `issues: on` hint or your words)".to_owned(),
        "creates public issues on this repository",
    );
    issues.recommended = f.issues;
    out.push(issues);
    for (n, text) in f.local_grants.iter().enumerate() {
        let mut item = Item::grant(
            format!("local:{}", n + 1),
            format!("Local allowance from your Goal loop hint: {text}"),
            "granted",
            "render --local-grant".to_owned(),
            "acts only in this working tree; the hint is yours",
        );
        item.extra = Extra::Text(text.clone());
        out.push(item);
    }
    for (n, text) in f.grants.iter().enumerate() {
        let mut item = Item::grant(
            format!("words:{}", n + 1),
            format!("Your own words: {text}"),
            "granted",
            "render --grant".to_owned(),
            "as you worded it",
        );
        item.ask = false;
        item.extra = Extra::Text(text.clone());
        out.push(item);
    }
    out.extend(ci_items(g, f, ci_editable));
    out
}

/// One item per rule of the door snapshot the loop will take, then the item for the
/// project's public-interface globs, or the error that makes the key unreadable.
/// A door item is not granted until the human selects it.
pub(super) fn door_items(doors: &Result<Vec<String>, MalformedDoors>) -> Vec<Item> {
    let globs = doors.as_deref().unwrap_or_default();
    let mut out: Vec<Item> = default_doors(globs)
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|door| {
            let rule = door["rule"].as_str()?;
            let patterns: Vec<&str> = door["globs"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let mut item = Item::grant(
                format!("door:{rule}"),
                format!(
                    "Let the loop change {rule} paths without a decision ({}).",
                    patterns.join(", ")
                ),
                "withheld",
                format!("select door:{rule} and record the answer; goal start snapshots it as preauthorised"),
                "a change to these paths is a one-way door the loop would otherwise park for a human",
            );
            item.recommended = false;
            Some(item)
        })
        .collect();
    let (label, state) = if let Err(error) = doors {
        (
            format!(
                "Public interfaces, wire formats and schemas (one-way-doors): the key is malformed: {error}. goal start refuses it."
            ),
            "malformed",
        )
    } else if globs.is_empty() {
        (
            "Public interfaces, wire formats and schemas (one-way-doors): none declared."
                .to_owned(),
            "unknown",
        )
    } else {
        (
            format!(
                "Public interfaces, wire formats and schemas (one-way-doors): {}.",
                globs.join(", ")
            ),
            "declared",
        )
    };
    let mut public = Item::grant(
        "one-way-doors".to_owned(),
        label,
        state,
        "set the Preferences key one-way-doors in .agents/memory/hex.md; goal start snapshots it with the default doors".to_owned(),
        "a public interface not listed here is classified as a two-way door",
    );
    public.ask = false;
    public.recommended = false;
    out.push(public);
    out
}

fn ci_items(g: &GoalFile, f: &Flags<'_>, ci_editable: bool) -> Vec<Item> {
    let mut lines = dod(&g.text);
    lines.extend(section(&g.text, "Context").0);
    let named = lines.join("\n");
    let mut out = Vec::new();
    for path in CI_PATHS
        .iter()
        .filter(|e| Path::new(&g.top).join(e.trim_end_matches('/')).exists())
    {
        let need = if ci_editable || named.contains(path.trim_end_matches('/')) {
            "needed"
        } else {
            "protected"
        };
        let free = f
            .unprotect
            .iter()
            .any(|u| u == path || u == path.trim_end_matches('/'));
        let mut item = Item::grant(
            format!("ci:{path}"),
            format!("Edit the CI configuration at {path} ({need})."),
            if free { "granted" } else { "withheld" },
            format!("render --grant <your choice> --unprotect {path} (the start line carries it)"),
            CI_RISK,
        );
        item.recommended = need == "needed";
        item.extra = Extra::Ci {
            need,
            path: (*path).to_owned(),
        };
        out.push(item);
    }
    out
}

/// The first `permissions.defaultMode` string of the settings files.
fn default_mode(files: &[SettingsFile]) -> Option<&str> {
    files.iter().find_map(|f| {
        f.data
            .as_ref()?
            .get("permissions")?
            .as_object()?
            .get("defaultMode")?
            .as_str()
    })
}

fn rule_item(
    id: &str,
    label: &str,
    rules: Vec<String>,
    risk: &'static str,
    stop: &'static str,
    have: bool,
) -> Item {
    let quoted: Vec<String> = rules.iter().map(|r| format!("`{r}`")).collect();
    Item {
        id: id.to_owned(),
        group: "client",
        label: label.to_owned(),
        state: if have { "granted" } else { "missing" },
        how: format!(
            "add {} to permissions.allow in {SETTINGS_LOCAL}",
            quoted.join(" and ")
        ),
        risk,
        ask: !have,
        recommended: true,
        extra: Extra::Client {
            rules,
            stop: Some(stop),
        },
    }
}

/// What the session needs to run unattended, read from the three settings files.
pub(super) fn client_items(files: &[SettingsFile]) -> Vec<Item> {
    let allowed: BTreeSet<String> = files.iter().flat_map(settings::allow).collect();
    let has = |rule: &str| allowed.contains(rule);
    let wide = has("Bash(git *)") || has("Bash");
    let spine = allow_rule();
    let have_spine = has(&spine) || has("Bash(python3 *)");
    let mut out = vec![
        rule_item(
            "allow-rule",
            "Run the hex spine script without a prompt.",
            vec![spine],
            "lets the session run this one script; a wildcard before its path would also run a copy in a checked-out PR",
            "running the hex spine",
            have_spine,
        ),
        rule_item(
            "commit",
            "Stage and commit the goal file and each step without a prompt.",
            GIT_RULES.map(str::to_owned).to_vec(),
            "lets the session create commits in this repository, on the feature branch the paste names",
            "git add and git commit",
            wide || GIT_RULES.iter().all(|r| has(r)),
        ),
    ];
    if driver_source().is_some() {
        out.push(rule_item(
            "driver",
            "Run the hex-drive workflow without a prompt.",
            vec![DRIVER_RULE.to_owned()],
            "lets the session start the shipped driver workflow",
            "starting Workflow(hex-drive)",
            has(DRIVER_RULE),
        ));
    }
    out.push(mode_item(default_mode(files)));
    out.push(guard_item(files));
    out.extend(depth_items());
    out
}

/// The two Claude Code environment settings a three-level loop needs. The client reads them
/// from its environment, so `granted` only when this process sees them and `unknown` otherwise.
fn depth_items() -> [Item; 2] {
    let item = |id: &str, what: &str, name: &str, value: &str| Item {
        id: id.to_owned(),
        group: "client",
        label: format!("{what} (Claude Code only): set {name}={value}."),
        state: if std::env::var(name).is_ok_and(|v| v == value) {
            "granted"
        } else {
            "unknown"
        },
        how: format!(
            "export {name}={value} before the client starts, or set it under env in a Claude Code settings file"
        ),
        risk: "without it the client cuts the third level or kills a long-running worker",
        ask: false,
        recommended: true,
        extra: Extra::Client {
            rules: Vec::new(),
            stop: None,
        },
    };
    [
        item(
            "env:spawn-depth",
            "Let a track lead start its own workers",
            "CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH",
            "2",
        ),
        item(
            "env:stall-timeout",
            "Keep a background worker alive for 30 minutes without output",
            "CLAUDE_ASYNC_AGENT_STALL_TIMEOUT_MS",
            "1800000",
        ),
    ]
}

fn mode_item(mode: Option<&str>) -> Item {
    let state = match mode {
        Some(m) if UNATTENDED_MODES.contains(&m) => "granted",
        Some(m) if ATTENDED_MODES.contains(&m) => "missing",
        _ => "unknown",
    };
    let missing = state == "missing";
    Item {
        id: "mode".to_owned(),
        group: "client",
        label: "Start the session in an unattended permission mode.".to_owned(),
        state,
        how: "start the client with its unattended mode (Claude Code: --permission-mode, or permissions.defaultMode in a settings file); it cannot be written from here".to_owned(),
        risk: if missing {
            "this session mode asks at each tool call outside the allow rules"
        } else {
            "every tool call outside the allow rules runs without a prompt in that mode"
        },
        ask: missing,
        recommended: missing,
        extra: Extra::Client {
            rules: Vec::new(),
            stop: Some("any tool call outside the allow rules"),
        },
    }
}

fn guard_item(files: &[SettingsFile]) -> Item {
    Item {
        id: "guard".to_owned(),
        group: "client",
        label: "Keep the loop going with the Stop gate of hex-guard.".to_owned(),
        state: if guard_probe(files).armed { "granted" } else { "unknown" },
        how: "armed: the paste is a bare pointer; otherwise the paste is a /goal line judged on the transcript".to_owned(),
        risk: "the Stop gate blocks the session from ending before `goal check` prints DONE",
        ask: false,
        recommended: false,
        extra: Extra::Client {
            rules: Vec::new(),
            stop: None,
        },
    }
}
