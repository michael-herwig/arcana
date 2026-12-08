//! `hex goal needs`: every permission a run needs, the human's answer, and `--apply`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::Flags;
use super::file::{self, GoalFile};
use super::items::{Item, SETTINGS_LOCAL, client_items, door_items, grant_items};
use super::render::held_acts;
use crate::cli::Ctx;
use crate::config::doors::one_way_doors;
use crate::doctor::settings::{self, SettingsFile};
use crate::doctor::settings_files;
use crate::envelope::Outcome;
use crate::fsutil;
use crate::invocation;
use crate::py::{read_text, shlex_quote};
use crate::report::Refusal;

/// What `goal needs` was asked for.
pub(super) struct Options<'a> {
    pub(super) goal: &'a str,
    pub(super) flags: Flags<'a>,
    pub(super) ci_editable: bool,
    pub(super) select: &'a [String],
    pub(super) record: bool,
    pub(super) apply: &'a [String],
    pub(super) check: bool,
}

fn needs_path(top: &Path) -> Result<PathBuf, Refusal> {
    Ok(file::hex_dir(top)?.join("goal-needs.json"))
}

/// The recorded answer for `rel`, `None` when absent, unreadable, malformed or for another goal file.
pub(super) fn read_needs(top: &Path, rel: &str) -> Option<Map<String, Value>> {
    let text = std::fs::read_to_string(needs_path(top).ok()?).ok()?;
    let Value::Object(d) = serde_json::from_str(&text).ok()? else {
        return None;
    };
    let strings = d.get("unprotect")?.as_array()?.iter().all(Value::is_string);
    (super::session::is_one(d.get("v"))
        && d.get("goal_file").and_then(Value::as_str) == Some(rel)
        && strings
        && d.get("client")?.is_object())
    .then_some(d)
}

/// The answer a selection of ids makes: render flags, what to apply, what stays a stop.
struct Answer {
    selected: Vec<String>,
    render_args: Vec<String>,
    apply: Vec<String>,
    manual: Vec<String>,
    stops: Vec<&'static str>,
    unprotect: Vec<String>,
    client: Map<String, Value>,
}

impl Answer {
    fn to_json(&self) -> Value {
        json!({"selected": self.selected, "render_args": self.render_args, "apply": self.apply,
               "manual": self.manual, "stops": self.stops, "unprotect": self.unprotect,
               "client": self.client})
    }
}

fn answer(
    grants: &[Item],
    client: &[Item],
    picked: &BTreeSet<&str>,
    held: &BTreeSet<&str>,
) -> Answer {
    let mut withhold: Vec<String> = held.iter().map(|a| (*a).to_owned()).collect();
    withhold.extend(
        grants
            .iter()
            .filter(|i| i.ask && !picked.contains(i.id.as_str()))
            .filter_map(|i| i.id.strip_prefix("act:"))
            .map(str::to_owned),
    );
    let mut args: Vec<String> = withhold
        .into_iter()
        .flat_map(|a| ["--withhold".to_owned(), a])
        .collect();
    if picked.contains("issues") {
        args.push("--issues".to_owned());
    }
    for item in grants {
        let on = picked.contains(item.id.as_str());
        if on && item.id.starts_with("local:") {
            args.extend(["--local-grant".to_owned(), item.text().to_owned()]);
        } else if item.id.starts_with("words:") {
            args.extend(["--grant".to_owned(), item.text().to_owned()]);
        } else if on && item.id.starts_with("ci:") {
            args.extend([
                "--grant".to_owned(),
                format!("CI changes allowed at {}, as the human chose", item.path()),
                "--unprotect".to_owned(),
                item.path().to_owned(),
            ]);
        }
    }
    let missing = |i: &&Item| i.state == "missing";
    let chosen = |i: &&Item| picked.contains(i.id.as_str());
    let stops: Vec<&'static str> = client
        .iter()
        .filter(missing)
        .filter(|i| !chosen(i))
        .filter_map(Item::stop)
        .collect();
    args.extend(
        stops
            .iter()
            .flat_map(|t| ["--stop".to_owned(), (*t).to_owned()]),
    );
    let ids = |keep: fn(&Item) -> bool| -> Vec<String> {
        client
            .iter()
            .filter(missing)
            .filter(chosen)
            .filter(|i| keep(i))
            .map(|i| i.id.clone())
            .collect()
    };
    let apply = ids(|i| !i.rules().is_empty());
    let manual = ids(|i| i.rules().is_empty());
    let state = |i: &Item| {
        if i.state == "granted" {
            "granted"
        } else if apply.contains(&i.id) {
            "applied"
        } else if manual.contains(&i.id) {
            "manual"
        } else {
            "stop"
        }
    };
    let by_client: Map<String, Value> = client
        .iter()
        .filter(|i| !i.is_env())
        .map(|i| (i.id.clone(), json!(state(i))))
        .collect();
    let unprotect = picked
        .iter()
        .filter(|id| id.starts_with("ci:"))
        .filter_map(|id| grants.iter().find(|i| i.id == **id))
        .map(|i| i.path().to_owned())
        .collect();
    Answer {
        selected: picked.iter().map(|s| (*s).to_owned()).collect(),
        render_args: args,
        apply,
        manual,
        stops,
        unprotect,
        client: by_client,
    }
}

/// Merges `rules` into `permissions.allow` of the settings file at `path`; true when it changed.
fn merge_rules(path: &Path, rules: &[String]) -> Result<bool, Refusal> {
    let fix = "fix or remove that file, then re-run";
    let mut data = Map::new();
    if path.exists() {
        let text = read_text(path)
            .map_err(|e| Refusal::new(format!("{} is not valid JSON: {e}", path.display()), fix))?;
        data = match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => map,
            Ok(_) => {
                return Err(Refusal::new(
                    format!("{} is not a JSON object", path.display()),
                    "fix that file, then re-run",
                ));
            }
            Err(e) => {
                return Err(Refusal::new(
                    format!("{} is not valid JSON: {e}", path.display()),
                    fix,
                ));
            }
        };
    }
    let not_list = || {
        Refusal::new(
            format!("{}: permissions.allow is not a list", path.display()),
            "fix that file, then re-run",
        )
    };
    let permissions = data
        .entry("permissions")
        .or_insert_with(|| Value::Object(Map::new()));
    let Value::Object(permissions) = permissions else {
        return Err(not_list());
    };
    let Value::Array(allow) = permissions
        .entry("allow")
        .or_insert_with(|| Value::Array(Vec::new()))
    else {
        return Err(not_list());
    };
    let present = settings::allow(&SettingsFile {
        path: path.to_path_buf(),
        data: Some(
            json!({"permissions": {"allow": allow.clone()}})
                .as_object()
                .cloned()
                .unwrap_or_default(),
        ),
        error: None,
    });
    let add: Vec<&String> = rules.iter().filter(|r| !present.contains(r)).collect();
    if add.is_empty() {
        return Ok(false);
    }
    allow.extend(add.into_iter().map(|r| Value::String(r.clone())));
    let mut body = serde_json::to_string_pretty(&Value::Object(data)).unwrap_or_default();
    body.push('\n');
    fsutil::atomic_write(path, body.as_bytes()).map_err(|e| file::write_failed(&e))?;
    Ok(true)
}

/// Writes the rules of the named missing client items into `<root>/.claude/settings.local.json`.
fn apply(root: &Path, ids: &[String], client: &[Item]) -> Result<Value, Refusal> {
    let find = |id: &String| client.iter().find(|i| i.id == *id);
    let bad: Vec<&str> = ids
        .iter()
        .filter(|id| find(id).is_none_or(|i| i.rules().is_empty()))
        .map(String::as_str)
        .collect();
    if !bad.is_empty() {
        let appliable: Vec<&str> = client
            .iter()
            .filter(|i| !i.rules().is_empty())
            .map(|i| i.id.as_str())
            .collect();
        return Err(Refusal::new(
            format!(
                "{} is not a client permission this run can apply",
                bad.join(", ")
            ),
            format!(
                "apply only ids from the client list of `goal needs` that carry a rule: {}",
                appliable.join(", ")
            ),
        ));
    }
    let target = root.join(SETTINGS_LOCAL);
    if !fsutil::inside(root, &target) {
        return Err(Refusal::new(
            format!("{} resolves outside the project root", target.display()),
            "make .claude/ a plain directory of the project",
        ));
    }
    // `--apply` writes the compiled invocation, as `doctor --fix` does; the item shows the rule it checks.
    let compiled = format!("Bash({} *)", invocation::COMPILED);
    let rules: Vec<String> = ids
        .iter()
        .filter_map(find)
        .filter(|i| i.state == "missing")
        .flat_map(|i| {
            if i.id == "allow-rule" {
                vec![compiled.clone()]
            } else {
                i.rules().to_vec()
            }
        })
        .collect();
    let changed = !rules.is_empty() && merge_rules(&target, &rules)?;
    let (written, unchanged): (Vec<&str>, Vec<&str>) = if changed {
        (vec![SETTINGS_LOCAL], Vec::new())
    } else {
        (Vec::new(), vec![SETTINGS_LOCAL])
    };
    Ok(json!({"written": written, "unchanged": unchanged, "rules": rules}))
}

/// The text-mode lines of a finished `needs`.
fn lines(result: &Map<String, Value>) -> Vec<String> {
    let text = |item: &Value, key: &str| item[key].as_str().unwrap_or_default().to_owned();
    let mut out = Vec::new();
    for group in ["grants", "client"] {
        out.push(format!("{group}:"));
        for item in result[group].as_array().into_iter().flatten() {
            let flag = if item["recommended"] == json!(true) {
                " recommended"
            } else {
                ""
            };
            out.push(format!(
                "- {} [{}]{flag}: {}",
                text(item, "id"),
                text(item, "state"),
                text(item, "label")
            ));
            out.push(format!("    how: {}", text(item, "how")));
            out.push(format!("    risk: {}", text(item, "risk")));
        }
    }
    if let Some(done) = result.get("apply") {
        let written: Vec<&str> = done["written"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        out.push(format!(
            "applied: {}",
            if written.is_empty() {
                "nothing to write".to_owned()
            } else {
                written.join(", ")
            }
        ));
    }
    if let Some(a) = result.get("answer") {
        let strings = |key: &str| -> Vec<&str> {
            a[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect()
        };
        let selected = strings("selected");
        out.push(format!(
            "answer: {}",
            if selected.is_empty() {
                "nothing selected".to_owned()
            } else {
                selected.join(", ")
            }
        ));
        let quoted: Vec<String> = strings("render_args")
            .into_iter()
            .map(shlex_quote)
            .collect();
        out.push(format!("render: {}", quoted.join(" ")));
    }
    if let Some(c) = result.get("check") {
        let failed: Vec<&str> = c["failed"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        out.push(format!(
            "check: {}",
            if failed.is_empty() {
                "ok".to_owned()
            } else {
                format!("missing {}", failed.join(", "))
            }
        ));
    }
    out
}

/// Runs `hex goal needs`.
pub(super) fn run(ctx: &Ctx, o: &Options<'_>) -> Outcome {
    needs(ctx.root(), o).unwrap_or_else(|refusal| refusal.outcome("goal needs"))
}

fn needs(root: &Path, o: &Options<'_>) -> Result<Outcome, Refusal> {
    let g = file::load(root, o.goal)?;
    let f = &o.flags;
    file::check_grants(f.grants.iter().chain(f.local_grants))?;
    file::check_unprotect(f.unprotect)?;
    let held = held_acts(f);
    let mut result = Map::new();
    result.insert("ok".to_owned(), json!(true));
    result.insert("command".to_owned(), json!("goal needs"));
    result.insert("goal_file".to_owned(), json!(g.rel));
    if !o.apply.is_empty() {
        result.insert(
            "apply".to_owned(),
            apply(root, o.apply, &client_items(&settings_files(root)))?,
        );
    }
    let mut grants = grant_items(&g, f, &held, o.ci_editable);
    // A malformed key is listed as malformed, never as none declared; `goal start` refuses it.
    grants.extend(door_items(&one_way_doors(&g.top)));
    let client = client_items(&settings_files(root));
    result.insert(
        "grants".to_owned(),
        grants.iter().map(Item::to_json).collect(),
    );
    result.insert(
        "client".to_owned(),
        client.iter().map(Item::to_json).collect(),
    );
    if !o.select.is_empty() || o.record {
        answer_step(&g, o, &grants, &client, &held, &mut result)?;
    }
    if o.check {
        let recorded = read_needs(&g.top, &g.rel).and_then(|d| d.get("client").cloned());
        let failed: Vec<&str> = client
            .iter()
            .filter(|i| i.state == "missing")
            .filter(|i| recorded.as_ref().and_then(|c| c.get(&i.id)) != Some(&json!("stop")))
            .map(|i| i.id.as_str())
            .collect();
        result.insert("ok".to_owned(), json!(failed.is_empty()));
        result.insert("check".to_owned(), json!({"failed": failed}));
    }
    let text = lines(&result);
    Ok(Outcome::envelope(result, text))
}

/// Validates `--select`, builds the answer and, with `--record`, writes it.
fn answer_step(
    g: &GoalFile,
    o: &Options<'_>,
    grants: &[Item],
    client: &[Item],
    held: &BTreeSet<&str>,
    result: &mut Map<String, Value>,
) -> Result<(), Refusal> {
    let offered: BTreeSet<&str> = grants
        .iter()
        .chain(client)
        .filter(|i| i.ask || (i.group == "client" && !i.is_env()))
        .map(|i| i.id.as_str())
        .collect();
    let bad: Vec<&str> = o
        .select
        .iter()
        .map(String::as_str)
        .filter(|id| !offered.contains(id))
        .collect();
    if !bad.is_empty() {
        return Err(Refusal::new(
            format!("{} is not an option of this list", bad.join(", ")),
            format!(
                "pick ids from `goal needs {}` that are offered (ask: true) or client items",
                g.rel
            ),
        ));
    }
    let picked: BTreeSet<&str> = o.select.iter().map(String::as_str).collect();
    let made = answer(grants, client, &picked, held);
    if o.record {
        let mut record = json!({"v": 1, "goal_file": g.rel, "at": file::stamp(),
                                "unprotect": made.unprotect, "client": made.client});
        // The key stays absent without a door answer, so the file keeps the shape the Python spine writes.
        let doors: Vec<&str> = picked
            .iter()
            .filter_map(|id| id.strip_prefix("door:"))
            .collect();
        if let (Some(map), false) = (record.as_object_mut(), doors.is_empty()) {
            map.insert("preauthorised".to_owned(), json!(doors));
        }
        file::write_json(&needs_path(&g.top)?, &record)?;
    }
    result.insert("answer".to_owned(), made.to_json());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_needs(root: &Path, options: &Options<'_>) -> Outcome {
        needs(root, options).unwrap_or_else(|refusal| refusal.outcome("goal needs"))
    }

    #[test]
    fn a_recorded_answer_is_read_only_for_its_own_goal_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let git = |args: &[&str]| crate::git::run(dir.path(), args).success();
        assert!(git(&["init", "-q"]));
        let record = |goal: &str| json!({"v": 1, "goal_file": goal, "unprotect": [], "client": {"commit": "stop"}});
        let path = dir.path().join(".git/hex/goal-needs.json");
        file::write_json(&path, &record("a.md")).expect("write");
        let top = crate::py::resolve(dir.path());
        assert!(read_needs(&top, "a.md").is_some());
        assert!(read_needs(&top, "b.md").is_none());
        std::fs::write(&path, "{").expect("break");
        assert!(read_needs(&top, "a.md").is_none());
    }

    #[test]
    fn a_recorded_version_one_may_be_a_float_or_true() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(crate::git::run(dir.path(), &["init", "-q"]).success());
        let path = dir.path().join(".git/hex/goal-needs.json");
        let top = crate::py::resolve(dir.path());
        for (v, ok) in [(json!(1.0), true), (json!(true), true), (json!(2), false)] {
            let record = json!({"v": v, "goal_file": "a.md", "unprotect": [], "client": {}});
            file::write_json(&path, &record).expect("write");
            assert_eq!(read_needs(&top, "a.md").is_some(), ok, "{v}");
        }
    }

    #[test]
    fn a_malformed_one_way_doors_key_is_reported_not_listed_as_none_declared() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(crate::git::run(dir.path(), &["init", "-q"]).success());
        let memory = dir.path().join(".agents/memory/hex.md");
        std::fs::create_dir_all(memory.parent().expect("parent")).expect("mkdir");
        std::fs::write(
            &memory,
            "# hex\n\n## Preferences\n\n```yaml\none-way-doors:\n  - ../x\n```\n",
        )
        .expect("memory");
        let goal = dir.path().join("goal.md");
        std::fs::write(&goal, "# Goal\n\n## Definition of done\n\n- [ ] work\n").expect("goal");
        let flags = Flags {
            grants: &[],
            local_grants: &[],
            withhold: &[],
            issues: false,
            unprotect: &[],
        };
        let goal = goal.to_string_lossy();
        let options = Options {
            goal: &goal,
            flags,
            ci_editable: false,
            select: &[],
            record: false,
            apply: &[],
            check: false,
        };
        let Outcome::Envelope { result, .. } = run_needs(dir.path(), &options) else {
            panic!("goal needs answers with an envelope");
        };
        let label = result["grants"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|item| item["id"] == json!("one-way-doors"))
            .and_then(|item| item["label"].as_str())
            .expect("the public-interface item is listed")
            .to_owned();
        assert!(label.contains("malformed"), "{label}");
        assert!(label.contains("../x"), "the error is named: {label}");
        assert!(!label.contains("none declared"), "{label}");
    }

    #[test]
    fn rules_merge_once_and_keep_other_keys() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("s.json");
        std::fs::write(
            &path,
            r#"{"env": {"A": "1"}, "permissions": {"allow": ["Bash(ls *)"]}}"#,
        )
        .expect("seed");
        let rules = vec!["Bash(git add *)".to_owned()];
        assert!(merge_rules(&path, &rules).expect("first"));
        assert!(!merge_rules(&path, &rules).expect("second"));
        let after: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("json");
        assert_eq!(
            after["permissions"]["allow"],
            json!(["Bash(ls *)", "Bash(git add *)"])
        );
        assert_eq!(after["env"], json!({"A": "1"}));
    }

    #[test]
    fn a_settings_file_of_the_wrong_shape_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("s.json");
        for body in [
            "[]",
            r#"{"permissions": 3}"#,
            r#"{"permissions": {"allow": "x"}}"#,
        ] {
            std::fs::write(&path, body).expect("seed");
            assert!(
                merge_rules(&path, &["Bash(x *)".to_owned()]).is_err(),
                "{body}"
            );
        }
    }
}
