//! Read-only forge queries. A failed read is `None` or an `unknown` state,
//! never "nothing found": an empty answer is not the same as no answer.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::command::{Params, command};
use super::{Detected, Kind, run_owned};
use crate::proc::Ran;

type Fields = Map<String, Value>;

/// Python truthiness of a JSON value.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// `v[key]`, or null when `v` is no object or lacks the key.
fn get(v: &Value, key: &str) -> Value {
    v.get(key).cloned().unwrap_or(Value::Null)
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn parse(res: &Ran) -> Option<Value> {
    if !res.present || res.code != 0 {
        return None;
    }
    serde_json::from_str(&res.stdout).ok()
}

/// Runs a read-only act; the parsed JSON, or `None` when the call, the exit
/// code, the JSON or the act's own parameters failed.
fn read(root: &Path, det: &Detected, act: &str, params: &Params) -> Option<Value> {
    let argv = command(det, act, params).ok()?;
    parse(&run_owned(&argv, Some(root)))
}

fn on_forge(det: &Detected) -> bool {
    det.forge != Kind::None
}

fn unknown_value() -> Fields {
    let mut m = Fields::new();
    m.insert("state".into(), json!("unknown"));
    m.insert("value".into(), Value::Null);
    m
}

fn state_url(state: &str, url: Value) -> Fields {
    let mut m = Fields::new();
    m.insert("state".into(), json!(state));
    m.insert("url".into(), url);
    m
}

/// The pull or merge request of `branch`: `number`, `base`, `draft`,
/// `auto_merge`, `state` (GitLab states mapped to GitHub's) and `url`.
/// `None` when there is no forge, no PR or the read failed.
#[must_use]
pub(crate) fn pr_for(root: &Path, det: &Detected, branch: &str) -> Option<Fields> {
    if !on_forge(det) {
        return None;
    }
    let params = Params {
        branch: Some(branch.to_owned()),
        ..Params::default()
    };
    let d = read(root, det, "pr-view", &params).filter(Value::is_object)?;
    let mut m = Fields::new();
    if det.forge == Kind::Github {
        m.insert("number".into(), get(&d, "number"));
        m.insert("base".into(), get(&d, "baseRefName"));
        m.insert("draft".into(), json!(truthy(&get(&d, "isDraft"))));
        m.insert(
            "auto_merge".into(),
            json!(truthy(&get(&d, "autoMergeRequest"))),
        );
        m.insert("state".into(), get(&d, "state"));
        m.insert("url".into(), get(&d, "url"));
    } else {
        let state = match text(&d, "state") {
            Some("opened") => json!("OPEN"),
            Some("merged") => json!("MERGED"),
            Some("closed" | "locked") => json!("CLOSED"),
            _ => Value::Null,
        };
        let any = |keys: [&str; 2]| keys.iter().any(|k| truthy(&get(&d, k)));
        m.insert("number".into(), get(&d, "iid"));
        m.insert("base".into(), get(&d, "target_branch"));
        m.insert("draft".into(), json!(any(["draft", "work_in_progress"])));
        m.insert(
            "auto_merge".into(),
            json!(any(["merge_when_pipeline_succeeds", "auto_merge_enabled"])),
        );
        m.insert("state".into(), state);
        m.insert("url".into(), get(&d, "web_url"));
    }
    Some(m)
}

fn run_row(
    id: Value,
    status: &str,
    conclusion: Value,
    url: Value,
    attempt: Value,
    workflow: Value,
) -> Fields {
    let mut m = Fields::new();
    m.insert("id".into(), id);
    m.insert("status".into(), json!(status));
    m.insert("conclusion".into(), conclusion);
    m.insert("url".into(), url);
    m.insert("attempt".into(), attempt);
    m.insert("workflow".into(), workflow);
    m
}

/// The workflow runs dispatched for `sha`, newest first as the forge lists
/// them: `id`, `status` (queued, running or completed), `conclusion`, `url`,
/// `attempt` (GitHub only) and `workflow`.
///
/// `None` when the read failed (missing CLI, exit code, bad JSON), never
/// "no runs"; an empty list only for a successful empty read.
#[must_use]
pub(crate) fn own_dispatch_runs(
    root: &Path,
    det: &Detected,
    sha: &str,
    _branch: &str,
) -> Option<Vec<Fields>> {
    if !on_forge(det) {
        return None;
    }
    let params = Params {
        sha: Some(sha.to_owned()),
        ..Params::default()
    };
    let d = read(root, det, "own-runs", &params)?;
    let list = d.as_array()?;
    let mut out = Vec::new();
    for r in list {
        if det.forge == Kind::Github {
            let status = match text(r, "status") {
                Some("in_progress") => "running",
                Some("completed") => "completed",
                _ => "queued",
            };
            let conclusion = Some(get(r, "conclusion"))
                .filter(truthy)
                .unwrap_or(Value::Null);
            out.push(run_row(
                get(r, "databaseId"),
                status,
                conclusion,
                get(r, "url"),
                get(r, "attempt"),
                get(r, "workflowName"),
            ));
        } else if text(r, "sha") == Some(sha) && matches!(text(r, "source"), Some("api" | "web")) {
            let (status, conclusion) = match text(r, "status") {
                Some("success") => ("completed", json!("success")),
                Some("failed") => ("completed", json!("failure")),
                Some("canceled") => ("completed", json!("cancelled")),
                Some("skipped") => ("completed", json!("skipped")),
                Some("running") => ("running", Value::Null),
                _ => ("queued", Value::Null),
            };
            out.push(run_row(
                get(r, "id"),
                status,
                conclusion,
                get(r, "web_url"),
                Value::Null,
                Value::Null,
            ));
        }
    }
    Some(out)
}

/// Only conclusion `success` is green: skipped, neutral, cancelled or a
/// missing conclusion on a completed run count as red.
fn gh_state(v: &Value) -> &'static str {
    if text(v, "status") != Some("completed") {
        "running"
    } else if text(v, "conclusion") == Some("success") {
        "green"
    } else {
        "red"
    }
}

fn id_text(v: &Value) -> Option<String> {
    match v {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

/// State of the full-suite run for `sha`: `green`, `red`, `running`, `absent`
/// (a successful read finds no run or job; skipped and manual GitLab jobs
/// read as absent) or `unknown` (the read failed). Returns `state` and `url`.
#[must_use]
pub(crate) fn full_suite_run(
    root: &Path,
    det: &Detected,
    sha: &str,
    branch: &str,
    workflow: &str,
    job: Option<&str>,
) -> Fields {
    let absent = || state_url("absent", Value::Null);
    let unknown = || state_url("unknown", Value::Null);
    let job = job.filter(|j| !j.is_empty());
    if det.forge == Kind::Github {
        let params = Params {
            sha: Some(sha.to_owned()),
            workflow: Some(workflow.to_owned()),
            ..Params::default()
        };
        let Some(d) = read(root, det, "full-suite-runs", &params) else {
            return unknown();
        };
        let Some(list) = d.as_array() else {
            return unknown();
        };
        let first = list
            .iter()
            .find(|r| matches!(text(r, "event"), Some("push" | "pull_request")));
        let Some(r) = first else {
            return absent();
        };
        let Some(job) = job else {
            return state_url(gh_state(r), get(r, "url"));
        };
        let run_id = id_text(&get(r, "databaseId"));
        let jobs = run_id.and_then(|id| {
            let params = Params {
                run_id: Some(id),
                ..Params::default()
            };
            read(root, det, "run-jobs", &params)
        });
        let Some(jobs) = jobs.filter(Value::is_object) else {
            return unknown();
        };
        let found = get(&jobs, "jobs");
        let found = found.as_array().map_or(&[][..], Vec::as_slice);
        return found
            .iter()
            .find(|j| text(j, "name") == Some(job))
            .map_or_else(absent, |j| state_url(gh_state(j), get(r, "url")));
    }
    if det.forge == Kind::Gitlab {
        let params = Params {
            branch: Some(branch.to_owned()),
            ..Params::default()
        };
        let Some(d) = read(root, det, "full-suite-runs", &params).filter(Value::is_object) else {
            return unknown();
        };
        if text(&d, "sha") != Some(sha) {
            return absent();
        }
        let want = job.unwrap_or(workflow);
        let jobs = get(&d, "jobs");
        let found = jobs.as_array().map_or(&[][..], Vec::as_slice);
        if let Some(j) = found.iter().find(|j| text(j, "name") == Some(want)) {
            let state = match text(j, "status") {
                Some("success") => "green",
                Some("failed" | "canceled") => "red",
                Some("skipped" | "manual") => "absent",
                _ => "running",
            };
            return state_url(state, get(&d, "web_url"));
        }
    }
    absent()
}

/// The checks a merge requires. GitHub: a `list` of contexts from the rules
/// payload; an empty payload is `unknown`, never "none", because classic
/// branch protection answers 200 with `[]`. GitLab: a `boolean`
/// (`only_allow_merge_if_pipeline_succeeds`), not a list of jobs.
#[must_use]
pub(crate) fn required_checks(root: &Path, det: &Detected, branch: &str) -> Fields {
    let params = Params {
        branch: Some(branch.to_owned()),
        ..Params::default()
    };
    let row = |kind: &str, value: Value, state: &str| {
        let mut m = Fields::new();
        m.insert("kind".into(), json!(kind));
        m.insert("value".into(), value);
        m.insert("state".into(), json!(state));
        m
    };
    match det.forge {
        Kind::Github => {
            let d = read(root, det, "required-checks", &params);
            let rules = d
                .as_ref()
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice);
            let names: Vec<Value> = rules
                .iter()
                .filter(|rule| text(rule, "type") == Some("required_status_checks"))
                .filter_map(|rule| {
                    get(&get(rule, "parameters"), "required_status_checks")
                        .as_array()
                        .cloned()
                })
                .flatten()
                .map(|c| get(&c, "context"))
                .filter(truthy)
                .collect();
            if names.is_empty() {
                row("list", Value::Null, "unknown")
            } else {
                row("list", Value::Array(names), "known")
            }
        }
        Kind::Gitlab => {
            let d = read(root, det, "required-checks", &params);
            match d
                .as_ref()
                .and_then(|d| d.get("only_allow_merge_if_pipeline_succeeds"))
            {
                Some(flag) => row("boolean", json!(truthy(flag)), "known"),
                None => row("boolean", Value::Null, "unknown"),
            }
        }
        Kind::None => row("list", Value::Null, "unknown"),
    }
}

/// The merge methods the repository allows: GitHub, the subset of `squash`,
/// `merge`, `rebase`; GitLab, the `merge_method` string.
#[must_use]
pub(crate) fn merge_strategy(root: &Path, det: &Detected) -> Fields {
    if !on_forge(det) {
        return unknown_value();
    }
    let Some(d) = read(root, det, "merge-strategy", &Params::default()).filter(Value::is_object)
    else {
        return unknown_value();
    };
    let value = if det.forge == Kind::Github {
        let allowed: Vec<Value> = [
            ("squash", "allow_squash_merge"),
            ("merge", "allow_merge_commit"),
            ("rebase", "allow_rebase_merge"),
        ]
        .iter()
        .filter(|(_, key)| truthy(&get(&d, key)))
        .map(|(name, _)| json!(name))
        .collect();
        (!allowed.is_empty()).then(|| Value::Array(allowed))
    } else {
        Some(get(&d, "merge_method")).filter(truthy)
    };
    value.map_or_else(unknown_value, |value| {
        let mut m = Fields::new();
        m.insert("state".into(), json!("known"));
        m.insert("value".into(), value);
        m
    })
}

/// The branch protection payload. An empty payload is `unknown`, never none.
#[must_use]
pub(crate) fn protection(root: &Path, det: &Detected, branch: &str) -> Fields {
    if !on_forge(det) {
        return unknown_value();
    }
    let params = Params {
        branch: Some(branch.to_owned()),
        ..Params::default()
    };
    match read(root, det, "protection", &params).filter(truthy) {
        Some(value) => {
            let mut m = Fields::new();
            m.insert("state".into(), json!("known"));
            m.insert("value".into(), value);
            m
        }
        None => unknown_value(),
    }
}

fn verdict(value: &str, detail: &str) -> Fields {
    let mut m = Fields::new();
    m.insert("value".into(), json!(value));
    m.insert("detail".into(), json!(detail));
    m
}

/// Whether the authenticated user may merge: `value` is `yes`, `no` or
/// `unknown` (any failed read, or no forge), with a `detail` sentence.
#[must_use]
pub(crate) fn can_merge(root: &Path, det: &Detected) -> Fields {
    let unknown = || verdict("unknown", "permission read failed or no forge");
    match det.forge {
        Kind::Github => {
            let Ok(mut argv) = command(det, "merge-strategy", &Params::default()) else {
                return unknown();
            };
            argv.extend(["--jq".to_owned(), ".permissions".to_owned()]);
            let Some(mut d) = parse(&run_owned(&argv, Some(root))) else {
                return unknown();
            };
            if let Some(inner) = d.get("permissions").filter(|p| p.is_object()) {
                d = inner.clone();
            }
            let Some(perms) = d.as_object() else {
                return unknown();
            };
            let keys = ["admin", "maintain", "push"];
            if !keys.iter().any(|k| perms.contains_key(*k)) {
                return unknown();
            }
            if keys.iter().any(|k| perms.get(*k).is_some_and(truthy)) {
                verdict(
                    "yes",
                    "push access; branch protection may still refuse the merge",
                )
            } else {
                verdict("no", "no push, maintain or admin permission")
            }
        }
        Kind::Gitlab => {
            let d = read(root, det, "merge-strategy", &Params::default());
            let Some(perms) = d
                .as_ref()
                .and_then(|d| d.get("permissions"))
                .filter(|p| p.is_object())
            else {
                return unknown();
            };
            let levels: Vec<i64> = ["project_access", "group_access"]
                .iter()
                .filter_map(|k| get(&get(perms, k), "access_level").as_i64())
                .collect();
            let Some(top) = levels.iter().max().copied() else {
                return unknown();
            };
            if top >= 40 {
                verdict("yes", &format!("access level {top} (maintainer or above)"))
            } else if top >= 30 {
                verdict(
                    "unknown",
                    "access level 30 (developer): depends on protected-branch settings",
                )
            } else {
                verdict("no", &format!("access level {top} is below developer"))
            }
        }
        Kind::None => unknown(),
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::forge::Source;
    use crate::forge::stub::Stub;

    fn det(forge: Kind, host: &str) -> Detected {
        Detected {
            forge,
            host: Some(host.to_owned()),
            repo: None,
            source: Source::Host,
        }
    }

    fn gh() -> Detected {
        det(Kind::Github, "github.com")
    }

    fn gl() -> Detected {
        det(Kind::Gitlab, "gitlab.com")
    }

    fn none() -> Detected {
        Detected {
            forge: Kind::None,
            host: None,
            repo: None,
            source: Source::None,
        }
    }

    fn root() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    fn reply(stub: &Stub, cli: &str, args: &[&str], body: &Value) {
        stub.respond(cli, args, &body.to_string(), "", 0);
    }

    fn state(m: &Fields) -> &str {
        m.get("state").and_then(Value::as_str).expect("state")
    }

    fn gh_pr(over: &Value) -> Value {
        let mut d = json!({"number": 12, "baseRefName": "develop", "isDraft": true,
            "autoMergeRequest": null, "state": "OPEN", "url": "https://github.com/o/r/pull/12"});
        if let (Some(d), Some(o)) = (d.as_object_mut(), over.as_object()) {
            d.extend(o.clone());
        }
        d
    }

    fn as_value(m: Fields) -> Value {
        Value::Object(m)
    }

    #[test]
    fn pr_for_github() {
        let (stub, dir) = (Stub::new(), root());
        reply(&stub, "gh", &["pr", "view", "feat"], &gh_pr(&json!({})));
        let got = pr_for(dir.path(), &gh(), "feat").map(as_value);
        assert_eq!(
            got,
            Some(
                json!({"number": 12, "base": "develop", "draft": true, "auto_merge": false,
                "state": "OPEN", "url": "https://github.com/o/r/pull/12"})
            )
        );
        let keys: Vec<String> = pr_for(dir.path(), &gh(), "feat")
            .expect("pr")
            .keys()
            .cloned()
            .collect();
        assert_eq!(
            keys,
            ["number", "base", "draft", "auto_merge", "state", "url"]
        );
    }

    #[test]
    fn pr_for_github_auto_merge_armed() {
        let (stub, dir) = (Stub::new(), root());
        reply(
            &stub,
            "gh",
            &["pr", "view", "feat"],
            &gh_pr(&json!({"autoMergeRequest": {"enabledBy": {"login": "x"}}})),
        );
        assert_eq!(
            pr_for(dir.path(), &gh(), "feat").expect("pr")["auto_merge"],
            json!(true)
        );
    }

    #[test]
    fn pr_for_gitlab_maps_fields_and_state() {
        let (stub, dir) = (Stub::new(), root());
        let mut mr = json!({"iid": 7, "target_branch": "main", "draft": false,
            "merge_when_pipeline_succeeds": true, "state": "opened",
            "web_url": "https://gitlab.com/g/p/-/merge_requests/7"});
        reply(&stub, "glab", &["mr", "view", "feat"], &mr);
        assert_eq!(
            pr_for(dir.path(), &gl(), "feat").map(as_value),
            Some(
                json!({"number": 7, "base": "main", "draft": false, "auto_merge": true,
                "state": "OPEN", "url": "https://gitlab.com/g/p/-/merge_requests/7"})
            )
        );
        for (from, want) in [
            ("merged", "MERGED"),
            ("closed", "CLOSED"),
            ("locked", "CLOSED"),
        ] {
            mr["state"] = json!(from);
            reply(&stub, "glab", &["mr", "view", "feat"], &mr);
            assert_eq!(
                pr_for(dir.path(), &gl(), "feat").expect("pr")["state"],
                json!(want)
            );
        }
    }

    #[test]
    fn pr_for_failed_read_is_none() {
        let (stub, dir) = (Stub::new(), root());
        stub.respond(
            "gh",
            &["pr", "view"],
            "",
            "no pull requests found for branch feat",
            1,
        );
        assert_eq!(pr_for(dir.path(), &gh(), "feat"), None);
    }

    #[test]
    fn pr_for_without_the_cli_or_with_garbage_is_none() {
        let (stub, dir) = (Stub::new(), root());
        assert_eq!(pr_for(dir.path(), &gh(), "feat"), None);
        stub.respond("gh", &["pr", "view"], "not json", "", 0);
        assert_eq!(pr_for(dir.path(), &gh(), "feat"), None);
    }

    #[test]
    fn pr_for_gitlab_unknown_state_is_none() {
        let (stub, dir) = (Stub::new(), root());
        reply(
            &stub,
            "glab",
            &["mr", "view", "feat"],
            &json!({"iid": 1, "target_branch": "main"}),
        );
        assert_eq!(
            pr_for(dir.path(), &gl(), "feat").expect("pr")["state"],
            Value::Null
        );
    }

    #[test]
    fn own_dispatch_runs_github_normalises_status() {
        let (stub, dir) = (Stub::new(), root());
        let runs = json!([
            {"databaseId": 3, "status": "in_progress", "conclusion": "", "url": "u3", "attempt": 2, "workflowName": "rel"},
            {"databaseId": 2, "status": "queued", "conclusion": null, "url": "u2", "attempt": 1, "workflowName": "rel"},
            {"databaseId": 1, "status": "completed", "conclusion": "failure", "url": "u1", "attempt": 1, "workflowName": "rel"}]);
        reply(
            &stub,
            "gh",
            &[
                "run",
                "list",
                "--commit",
                "abc",
                "--event",
                "workflow_dispatch",
            ],
            &runs,
        );
        let got: Vec<Value> = own_dispatch_runs(dir.path(), &gh(), "abc", "feat")
            .expect("runs")
            .into_iter()
            .map(as_value)
            .collect();
        assert_eq!(
            got,
            vec![
                json!({"id": 3, "status": "running", "conclusion": null, "url": "u3", "attempt": 2, "workflow": "rel"}),
                json!({"id": 2, "status": "queued", "conclusion": null, "url": "u2", "attempt": 1, "workflow": "rel"}),
                json!({"id": 1, "status": "completed", "conclusion": "failure", "url": "u1", "attempt": 1, "workflow": "rel"}),
            ]
        );
    }

    #[test]
    fn own_dispatch_runs_gitlab_lists_pipelines_for_the_sha() {
        let (stub, dir) = (Stub::new(), root());
        let pipes = json!([
            {"id": 10, "sha": "abc", "source": "push", "status": "success", "web_url": "u10"},
            {"id": 9, "sha": "abc", "source": "api", "status": "failed", "web_url": "u9"},
            {"id": 8, "sha": "abc", "source": "web", "status": "running", "web_url": "u8"},
            {"id": 7, "sha": "other", "source": "api", "status": "success", "web_url": "u7"}]);
        reply(
            &stub,
            "glab",
            &["api", "projects/:id/pipelines?sha=abc"],
            &pipes,
        );
        let got = own_dispatch_runs(dir.path(), &gl(), "abc", "feat").expect("runs");
        let rows: Vec<(Value, Value, Value)> = got
            .iter()
            .map(|r| {
                (
                    r["id"].clone(),
                    r["status"].clone(),
                    r["conclusion"].clone(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                (json!(9), json!("completed"), json!("failure")),
                (json!(8), json!("running"), Value::Null)
            ]
        );
        assert_eq!(own_dispatch_runs(dir.path(), &gl(), "zzz", "feat"), None);
    }

    #[test]
    fn own_dispatch_runs_empty_reads_are_lists() {
        let (stub, dir) = (Stub::new(), root());
        stub.respond(
            "glab",
            &["api", "projects/:id/pipelines?sha=abc"],
            "[]",
            "",
            0,
        );
        assert_eq!(
            own_dispatch_runs(dir.path(), &gl(), "abc", "feat"),
            Some(vec![])
        );
        stub.respond("gh", &["run", "list"], "[]", "", 0);
        assert_eq!(
            own_dispatch_runs(dir.path(), &gh(), "abc", "feat"),
            Some(vec![])
        );
    }

    #[test]
    fn own_dispatch_runs_failed_read_is_none_never_empty() {
        for (out, code) in [("", 1), ("not json", 0), ("{\"a\": 1}", 0)] {
            let (stub, dir) = (Stub::new(), root());
            stub.respond("gh", &["run", "list"], out, "", code);
            assert_eq!(
                own_dispatch_runs(dir.path(), &gh(), "abc", "feat"),
                None,
                "{out:?} {code}"
            );
        }
    }

    #[test]
    fn own_dispatch_runs_without_the_cli_is_none() {
        let (_stub, dir) = (Stub::new(), root());
        assert_eq!(own_dispatch_runs(dir.path(), &gh(), "abc", "feat"), None);
        assert_eq!(own_dispatch_runs(dir.path(), &none(), "abc", "feat"), None);
    }

    fn full_runs(stub: &Stub, runs: &Value) {
        reply(
            stub,
            "gh",
            &["run", "list", "--commit", "abc", "--workflow", "ci.yml"],
            runs,
        );
    }

    fn suite(dir: &Path, det: &Detected, job: Option<&str>) -> Fields {
        full_suite_run(dir, det, "abc", "feat", "ci.yml", job)
    }

    #[test]
    fn full_suite_run_github_whole_workflow() {
        for (event, status, conclusion, want) in [
            ("push", "completed", "success", "green"),
            ("pull_request", "completed", "failure", "red"),
            ("push", "in_progress", "", "running"),
            ("push", "queued", "", "running"),
        ] {
            let (stub, dir) = (Stub::new(), root());
            full_runs(
                &stub,
                &json!([{"databaseId": 5, "event": event, "status": status, "conclusion": conclusion, "url": "u"}]),
            );
            assert_eq!(
                as_value(suite(dir.path(), &gh(), None)),
                json!({"state": want, "url": "u"})
            );
        }
    }

    #[test]
    fn full_suite_run_github_ignores_dispatch_runs_and_reports_absent() {
        let (stub, dir) = (Stub::new(), root());
        full_runs(
            &stub,
            &json!([{"databaseId": 5, "event": "workflow_dispatch", "status": "completed", "conclusion": "success", "url": "u"}]),
        );
        assert_eq!(state(&suite(dir.path(), &gh(), None)), "absent");
        full_runs(&stub, &json!([]));
        assert_eq!(state(&suite(dir.path(), &gh(), None)), "absent");
    }

    #[test]
    fn full_suite_run_github_named_job() {
        let (stub, dir) = (Stub::new(), root());
        full_runs(
            &stub,
            &json!([{"databaseId": 5, "event": "push", "status": "completed", "conclusion": "success", "url": "u"}]),
        );
        reply(
            &stub,
            "gh",
            &["run", "view", "5", "--json", "jobs"],
            &json!({"jobs": [{"name": "lint", "status": "completed", "conclusion": "success"},
                {"name": "full", "status": "in_progress", "conclusion": ""}]}),
        );
        assert_eq!(state(&suite(dir.path(), &gh(), Some("full"))), "running");
        assert_eq!(state(&suite(dir.path(), &gh(), Some("lint"))), "green");
        assert_eq!(state(&suite(dir.path(), &gh(), Some("nope"))), "absent");
    }

    #[test]
    fn full_suite_run_gitlab_job_status() {
        for (status, want) in [
            ("success", "green"),
            ("running", "running"),
            ("failed", "red"),
            ("skipped", "absent"),
            ("manual", "absent"),
            ("canceled", "red"),
            ("pending", "running"),
            ("created", "running"),
        ] {
            let (stub, dir) = (Stub::new(), root());
            let pipe = json!({"id": 9, "sha": "abc", "web_url": "u", "jobs": [{"name": "full", "status": status}]});
            reply(&stub, "glab", &["ci", "get"], &pipe);
            assert_eq!(
                state(&suite(dir.path(), &gl(), Some("full"))),
                want,
                "{status}"
            );
        }
    }

    #[test]
    fn full_suite_run_gitlab_wrong_sha_or_job_is_absent() {
        let (stub, dir) = (Stub::new(), root());
        let mut pipe = json!({"id": 9, "sha": "zzz", "web_url": "u", "jobs": [{"name": "full", "status": "success"}]});
        reply(&stub, "glab", &["ci", "get"], &pipe);
        assert_eq!(state(&suite(dir.path(), &gl(), Some("full"))), "absent");
        pipe["sha"] = json!("abc");
        reply(&stub, "glab", &["ci", "get"], &pipe);
        assert_eq!(state(&suite(dir.path(), &gl(), Some("other"))), "absent");
    }

    #[test]
    fn full_suite_run_failed_reads_are_unknown_not_absent() {
        let (stub, dir) = (Stub::new(), root());
        assert_eq!(state(&suite(dir.path(), &gh(), None)), "unknown");
        stub.respond("gh", &["run", "list"], "", "", 1);
        assert_eq!(state(&suite(dir.path(), &gh(), None)), "unknown");
        stub.respond(
            "gh",
            &["run", "list"],
            &json!([{"databaseId": 5, "event": "push", "status": "completed", "conclusion": "success", "url": "u"}]).to_string(),
            "",
            0,
        );
        assert_eq!(state(&suite(dir.path(), &gh(), Some("full"))), "unknown");
        stub.respond("glab", &["ci", "get"], "", "", 1);
        assert_eq!(state(&suite(dir.path(), &gl(), Some("full"))), "unknown");
    }

    #[test]
    fn full_suite_run_only_success_is_green() {
        for conclusion in ["skipped", "neutral", "cancelled", ""] {
            let (stub, dir) = (Stub::new(), root());
            full_runs(
                &stub,
                &json!([{"databaseId": 5, "event": "push", "status": "completed", "conclusion": conclusion, "url": "u"}]),
            );
            assert_eq!(
                state(&suite(dir.path(), &gh(), None)),
                "red",
                "{conclusion:?}"
            );
        }
    }

    #[test]
    fn github_required_checks_list() {
        let (stub, dir) = (Stub::new(), root());
        let rules = json!([{"type": "pull_request", "parameters": {}},
            {"type": "required_status_checks", "parameters": {"required_status_checks": [{"context": "build"}, {"context": "test"}]}}]);
        reply(
            &stub,
            "gh",
            &["api", "repos/{owner}/{repo}/rules/branches/main"],
            &rules,
        );
        assert_eq!(
            as_value(required_checks(dir.path(), &gh(), "main")),
            json!({"kind": "list", "value": ["build", "test"], "state": "known"})
        );
    }

    #[test]
    fn github_empty_rules_are_unknown_never_none() {
        for payload in ["[]", r#"[{"type": "pull_request", "parameters": {}}]"#] {
            let (stub, dir) = (Stub::new(), root());
            stub.respond(
                "gh",
                &["api", "repos/{owner}/{repo}/rules/branches/main"],
                payload,
                "",
                0,
            );
            assert_eq!(
                as_value(required_checks(dir.path(), &gh(), "main")),
                json!({"kind": "list", "value": null, "state": "unknown"})
            );
        }
    }

    #[test]
    fn github_required_checks_failed_read_is_unknown() {
        let (stub, dir) = (Stub::new(), root());
        stub.respond("gh", &["api"], "", "", 1);
        assert_eq!(
            state(&required_checks(dir.path(), &gh(), "main")),
            "unknown"
        );
    }

    #[test]
    fn gitlab_required_checks_is_a_boolean() {
        for flag in [true, false] {
            let (stub, dir) = (Stub::new(), root());
            reply(
                &stub,
                "glab",
                &["api", "projects/:id"],
                &json!({"only_allow_merge_if_pipeline_succeeds": flag}),
            );
            assert_eq!(
                as_value(required_checks(dir.path(), &gl(), "main")),
                json!({"kind": "boolean", "value": flag, "state": "known"})
            );
        }
    }

    #[test]
    fn gitlab_required_checks_failed_read_is_unknown() {
        let (stub, dir) = (Stub::new(), root());
        stub.respond("glab", &["api"], "", "", 1);
        assert_eq!(
            as_value(required_checks(dir.path(), &gl(), "main")),
            json!({"kind": "boolean", "value": null, "state": "unknown"})
        );
    }

    #[test]
    fn can_merge_github() {
        for (perms, want) in [
            (
                json!({"admin": false, "maintain": false, "push": true, "pull": true}),
                "yes",
            ),
            (json!({"admin": true}), "yes"),
            (
                json!({"admin": false, "maintain": false, "push": false, "pull": true}),
                "no",
            ),
        ] {
            let (stub, dir) = (Stub::new(), root());
            reply(&stub, "gh", &["api", "repos/{owner}/{repo}"], &perms);
            let res = can_merge(dir.path(), &gh());
            assert_eq!(res["value"], json!(want));
            let detail = res["detail"].as_str().expect("detail");
            assert_ne!(detail, "");
            assert!(want != "yes" || detail.contains("protection"), "{detail}");
        }
    }

    #[test]
    fn can_merge_gitlab_access_levels() {
        for (level, want) in [(50, "yes"), (40, "yes"), (30, "unknown"), (20, "no")] {
            let (stub, dir) = (Stub::new(), root());
            let body = json!({"permissions": {"project_access": {"access_level": level}, "group_access": null}});
            reply(&stub, "glab", &["api", "projects/:id"], &body);
            assert_eq!(
                can_merge(dir.path(), &gl())["value"],
                json!(want),
                "{level}"
            );
        }
    }

    #[test]
    fn can_merge_gitlab_takes_the_higher_of_project_and_group() {
        let (stub, dir) = (Stub::new(), root());
        let body = json!({"permissions": {"project_access": {"access_level": 30}, "group_access": {"access_level": 40}}});
        reply(&stub, "glab", &["api", "projects/:id"], &body);
        assert_eq!(can_merge(dir.path(), &gl())["value"], json!("yes"));
    }

    #[test]
    fn can_merge_failed_read_is_unknown() {
        let (stub, dir) = (Stub::new(), root());
        assert_eq!(can_merge(dir.path(), &gh())["value"], json!("unknown"));
        stub.respond("glab", &["api"], "", "", 1);
        assert_eq!(can_merge(dir.path(), &gl())["value"], json!("unknown"));
        assert_eq!(can_merge(dir.path(), &none())["value"], json!("unknown"));
    }

    #[test]
    fn can_merge_github_empty_permissions_are_unknown() {
        for perms in ["{}", r#"{"permissions": {}}"#, r#"{"pull": true}"#] {
            let (stub, dir) = (Stub::new(), root());
            stub.respond("gh", &["api", "repos/{owner}/{repo}"], perms, "", 0);
            assert_eq!(
                can_merge(dir.path(), &gh())["value"],
                json!("unknown"),
                "{perms}"
            );
        }
    }

    #[test]
    fn merge_strategy_and_protection_reads() {
        let (stub, dir) = (Stub::new(), root());
        reply(
            &stub,
            "gh",
            &["api", "repos/{owner}/{repo}"],
            &json!({"allow_squash_merge": true, "allow_merge_commit": false, "allow_rebase_merge": true}),
        );
        assert_eq!(
            as_value(merge_strategy(dir.path(), &gh())),
            json!({"state": "known", "value": ["squash", "rebase"]})
        );
        reply(
            &stub,
            "glab",
            &["api", "projects/:id"],
            &json!({"merge_method": "ff"}),
        );
        assert_eq!(
            as_value(merge_strategy(dir.path(), &gl())),
            json!({"state": "known", "value": "ff"})
        );
        stub.respond(
            "gh",
            &["api", "repos/{owner}/{repo}/rules/branches/main"],
            "[]",
            "",
            0,
        );
        assert_eq!(state(&protection(dir.path(), &gh(), "main")), "unknown");
        reply(
            &stub,
            "glab",
            &["api", "projects/:id/protected_branches"],
            &json!([{"name": "main"}]),
        );
        assert_eq!(
            as_value(protection(dir.path(), &gl(), "main")),
            json!({"state": "known", "value": [{"name": "main"}]})
        );
    }
}
