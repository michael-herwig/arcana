//! The forge command map: one argv per act. Every value is one argv element;
//! no shell string is ever built.

use std::fmt;

use super::{Detected, Kind};
use crate::py::{read_text, repr, url_quote};

/// Every act the map knows.
pub(crate) const ACTS: [&str; 16] = [
    "issue-create",
    "auth-status",
    "merge-strategy",
    "protection",
    "required-checks",
    "pr-view",
    "pr-create",
    "pr-edit-body",
    "pr-retarget",
    "pr-ready",
    "workflow-dispatch",
    "run-watch",
    "run-rerun-failed",
    "full-suite-runs",
    "run-jobs",
    "own-runs",
];

const DEFAULT_HOSTS: [&str; 2] = ["github.com", "gitlab.com"];
const API_ACTS: [&str; 3] = ["merge-strategy", "protection", "required-checks"];

/// An act the map cannot build: unknown act, no forge, a missing parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CommandError(pub(crate) String);

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CommandError {}

/// Parameters of an act. An empty string counts as missing, like Python's falsy values.
#[derive(Debug, Clone, Default)]
pub(crate) struct Params {
    pub(crate) branch: Option<String>,
    pub(crate) sha: Option<String>,
    pub(crate) workflow: Option<String>,
    pub(crate) run_id: Option<String>,
    pub(crate) number: Option<String>,
    pub(crate) body_file: Option<String>,
    /// Body text; `Some("")` is a real, empty body.
    pub(crate) body: Option<String>,
    pub(crate) title: Option<String>,
    pub(crate) base: Option<String>,
    pub(crate) repo: Option<String>,
    pub(crate) host: Option<String>,
    pub(crate) draft: bool,
}

type Built = Result<Vec<String>, CommandError>;

fn set(value: Option<&String>) -> Option<&str> {
    value.map(String::as_str).filter(|v| !v.is_empty())
}

fn need<'a>(value: Option<&'a String>, name: &str) -> Result<&'a str, CommandError> {
    set(value).ok_or_else(|| CommandError(format!("missing parameter {}", repr(name))))
}

fn strings(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

/// `-R <host>/<owner/repo>`: names the host whenever it is known.
fn tracker(p: &Params) -> Result<String, CommandError> {
    let repo = need(p.repo.as_ref(), "repo")?;
    Ok(match set(p.host.as_ref()) {
        Some(host) => format!("{host}/{repo}"),
        None => repo.to_owned(),
    })
}

/// A PR is addressed by number, else by branch.
fn pr_ref(p: &Params) -> Result<&str, CommandError> {
    set(p.number.as_ref()).map_or_else(|| need(p.branch.as_ref(), "branch"), Ok)
}

fn body(p: &Params, github: bool) -> Built {
    let text = if let Some(text) = &p.body {
        text.clone()
    } else if let Some(file) = set(p.body_file.as_ref()) {
        if github {
            return Ok(strings(&["--body-file", file]));
        }
        // GitLab has no body-file flag, so this is the one file the module reads.
        read_text(std::path::Path::new(file))
            .map_err(|e| CommandError(format!("body_file unreadable: {e}")))?
    } else {
        return Err(CommandError("missing parameter 'body_file'".to_owned()));
    };
    Ok(vec![
        if github { "--body" } else { "--description" }.to_owned(),
        text,
    ])
}

fn with_title(p: &Params) -> Vec<String> {
    set(p.title.as_ref()).map_or_else(Vec::new, |t| vec!["--title".to_owned(), t.to_owned()])
}

fn draft(p: &Params) -> Vec<String> {
    if p.draft {
        strings(&["--draft"])
    } else {
        Vec::new()
    }
}

fn cat(mut head: Vec<String>, tail: Vec<String>) -> Vec<String> {
    head.extend(tail);
    head
}

fn gh(act: &str, p: &Params) -> Built {
    let host_arg = |base: &[&str]| {
        let mut argv = strings(base);
        if let Some(host) = set(p.host.as_ref()) {
            argv.extend(strings(&["--hostname", host]));
        }
        argv
    };
    Ok(match act {
        "auth-status" => host_arg(&["gh", "auth", "status"]),
        "merge-strategy" => strings(&["gh", "api", "repos/{owner}/{repo}"]),
        "protection" | "required-checks" => {
            let branch = need(p.branch.as_ref(), "branch")?;
            // Unencoded, a `/` makes the forge answer with the rules of another branch.
            let segment = match branch {
                "<branch>" => branch.to_owned(),
                name => url_quote(name),
            };
            strings(&[
                "gh",
                "api",
                &format!("repos/{{owner}}/{{repo}}/rules/branches/{segment}"),
            ])
        }
        "issue-create" => {
            let mut argv = strings(&["gh", "issue", "create", "-R", &tracker(p)?, "--title"]);
            argv.push(need(p.title.as_ref(), "title")?.to_owned());
            cat(argv, body(p, true)?)
        }
        "pr-view" => strings(&[
            "gh",
            "pr",
            "view",
            pr_ref(p)?,
            "--json",
            "number,baseRefName,isDraft,autoMergeRequest,state,url",
        ]),
        "pr-create" => {
            let b = need(p.branch.as_ref(), "branch")?;
            let base = need(p.base.as_ref(), "base")?;
            let title = need(p.title.as_ref(), "title")?;
            let head = strings(&[
                "gh", "pr", "create", "--head", b, "--base", base, "--title", title,
            ]);
            cat(cat(head, body(p, true)?), draft(p))
        }
        "pr-edit-body" => {
            let head = strings(&["gh", "pr", "edit", pr_ref(p)?]);
            cat(cat(head, with_title(p)), body(p, true)?)
        }
        "pr-retarget" => strings(&[
            "gh",
            "pr",
            "edit",
            pr_ref(p)?,
            "--base",
            need(p.base.as_ref(), "base")?,
        ]),
        "pr-ready" => strings(&["gh", "pr", "ready", pr_ref(p)?]),
        _ => gh_runs(act, p)?,
    })
}

/// The GitHub acts about workflows and runs.
fn gh_runs(act: &str, p: &Params) -> Built {
    Ok(match act {
        "workflow-dispatch" => {
            let w = need(p.workflow.as_ref(), "workflow")?;
            let b = need(p.branch.as_ref(), "branch")?;
            strings(&["gh", "workflow", "run", w, "--ref", b])
        }
        "run-watch" => strings(&["gh", "run", "watch", need(p.run_id.as_ref(), "run_id")?]),
        "run-rerun-failed" => strings(&[
            "gh",
            "run",
            "rerun",
            need(p.run_id.as_ref(), "run_id")?,
            "--failed",
        ]),
        "full-suite-runs" => {
            let s = need(p.sha.as_ref(), "sha")?;
            let w = need(p.workflow.as_ref(), "workflow")?;
            strings(&[
                "gh",
                "run",
                "list",
                "--commit",
                s,
                "--workflow",
                w,
                "--json",
                "databaseId,event,status,conclusion,url",
            ])
        }
        "run-jobs" => strings(&[
            "gh",
            "run",
            "view",
            need(p.run_id.as_ref(), "run_id")?,
            "--json",
            "jobs",
        ]),
        // "own-runs": not in forge.md's table; it backs re-entry's `run`.
        _ => strings(&[
            "gh",
            "run",
            "list",
            "--commit",
            need(p.sha.as_ref(), "sha")?,
            "--event",
            "workflow_dispatch",
            "--json",
            "databaseId,status,conclusion,url,workflowName,attempt",
        ]),
    })
}

fn glab(act: &str, p: &Params) -> Built {
    Ok(match act {
        "auth-status" => {
            let mut argv = strings(&["glab", "auth", "status"]);
            if let Some(host) = set(p.host.as_ref()) {
                argv.extend(strings(&["--hostname", host]));
            }
            argv
        }
        "merge-strategy" | "required-checks" => strings(&["glab", "api", "projects/:id"]),
        "protection" => strings(&["glab", "api", "projects/:id/protected_branches"]),
        "issue-create" => {
            let mut argv = strings(&["glab", "issue", "create", "-R", &tracker(p)?, "--title"]);
            argv.push(need(p.title.as_ref(), "title")?.to_owned());
            cat(argv, body(p, false)?)
        }
        "own-runs" => strings(&[
            "glab",
            "api",
            &format!(
                "projects/:id/pipelines?sha={}",
                need(p.sha.as_ref(), "sha")?
            ),
        ]),
        "pr-view" => strings(&["glab", "mr", "view", pr_ref(p)?, "-F", "json"]),
        "pr-create" => {
            let b = need(p.branch.as_ref(), "branch")?;
            let base = need(p.base.as_ref(), "base")?;
            let title = need(p.title.as_ref(), "title")?;
            let head = strings(&[
                "glab",
                "mr",
                "create",
                "--source-branch",
                b,
                "--target-branch",
                base,
                "--title",
                title,
                "--yes",
            ]);
            cat(cat(head, body(p, false)?), draft(p))
        }
        "pr-edit-body" => {
            let head = strings(&["glab", "mr", "update", pr_ref(p)?]);
            cat(cat(head, with_title(p)), body(p, false)?)
        }
        "pr-retarget" => strings(&[
            "glab",
            "mr",
            "update",
            pr_ref(p)?,
            "--target-branch",
            need(p.base.as_ref(), "base")?,
        ]),
        "pr-ready" => strings(&["glab", "mr", "update", pr_ref(p)?, "--ready"]),
        "workflow-dispatch" => strings(&[
            "glab",
            "ci",
            "run",
            "--branch",
            need(p.branch.as_ref(), "branch")?,
        ]),
        "run-watch" => strings(&[
            "glab",
            "ci",
            "status",
            "--branch",
            need(p.branch.as_ref(), "branch")?,
        ]),
        "run-rerun-failed" => strings(&["glab", "ci", "retry"]),
        // "full-suite-runs" and "run-jobs"
        _ => strings(&[
            "glab",
            "ci",
            "get",
            "--branch",
            need(p.branch.as_ref(), "branch")?,
            "--output",
            "json",
        ]),
    })
}

/// The argv for `act` on the detected forge. API acts get `--hostname <host>`
/// when the host is not github.com or gitlab.com.
///
/// # Errors
/// An unknown act, no forge, or a missing parameter.
pub(crate) fn command(det: &Detected, act: &str, params: &Params) -> Built {
    if !ACTS.contains(&act) {
        return Err(CommandError(format!("unknown act {}", repr(act))));
    }
    if det.forge == Kind::None {
        return Err(CommandError(format!("no forge to build {} for", repr(act))));
    }
    let mut p = params.clone();
    if matches!(act, "auth-status" | "issue-create") && set(p.host.as_ref()).is_none() {
        p.host.clone_from(&det.host);
    }
    if act == "issue-create" && set(p.repo.as_ref()).is_none() {
        p.repo.clone_from(&det.repo);
    }
    let mut argv = if det.forge == Kind::Github {
        gh(act, &p)?
    } else {
        glab(act, &p)?
    };
    if API_ACTS.contains(&act) {
        let host = set(p.host.as_ref()).or_else(|| set(det.host.as_ref()));
        if let Some(host) = host.filter(|h| !DEFAULT_HOSTS.contains(h)) {
            argv.extend(strings(&["--hostname", host]));
        }
    }
    Ok(argv)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::Source;

    fn det(forge: Kind, host: Option<&str>, repo: Option<&str>) -> Detected {
        Detected {
            forge,
            host: host.map(str::to_owned),
            repo: repo.map(str::to_owned),
            source: Source::Host,
        }
    }

    fn s(v: &str) -> Option<String> {
        v.to_owned().into()
    }

    fn gh_det() -> Detected {
        det(Kind::Github, Some("github.com"), Some("o/r"))
    }

    fn gl_det() -> Detected {
        det(Kind::Gitlab, Some("gitlab.com"), Some("g/p"))
    }

    fn p() -> Params {
        Params {
            branch: s("feat"),
            sha: s(&"a".repeat(40)),
            workflow: s("ci.yml"),
            run_id: s("77"),
            number: s("12"),
            base: s("main"),
            title: s("feat: x"),
            body_file: s("/dev/null"),
            host: s("git.example.com"),
            ..Params::default()
        }
    }

    fn words(parts: &[&str]) -> Vec<String> {
        strings(parts)
    }

    #[test]
    fn command_map_auth_and_api_acts() {
        let host = ["--hostname", "git.example.com"];
        let with_host = |base: &[&str]| {
            let mut v = words(base);
            v.extend(words(&host));
            v
        };
        let cases: Vec<(&str, Vec<String>, Vec<String>)> = vec![
            (
                "auth-status",
                with_host(&["gh", "auth", "status"]),
                with_host(&["glab", "auth", "status"]),
            ),
            (
                "merge-strategy",
                with_host(&["gh", "api", "repos/{owner}/{repo}"]),
                with_host(&["glab", "api", "projects/:id"]),
            ),
            (
                "protection",
                with_host(&["gh", "api", "repos/{owner}/{repo}/rules/branches/feat"]),
                with_host(&["glab", "api", "projects/:id/protected_branches"]),
            ),
            (
                "required-checks",
                with_host(&["gh", "api", "repos/{owner}/{repo}/rules/branches/feat"]),
                with_host(&["glab", "api", "projects/:id"]),
            ),
            (
                "pr-view",
                words(&[
                    "gh",
                    "pr",
                    "view",
                    "12",
                    "--json",
                    "number,baseRefName,isDraft,autoMergeRequest,state,url",
                ]),
                words(&["glab", "mr", "view", "12", "-F", "json"]),
            ),
        ];
        check(cases);
    }

    #[test]
    fn command_map_pr_and_run_acts() {
        let sha = "a".repeat(40);
        let json = "databaseId,event,status,conclusion,url";
        let own = "databaseId,status,conclusion,url,workflowName,attempt";
        let ci_get = words(&["glab", "ci", "get", "--branch", "feat", "--output", "json"]);
        let cases: Vec<(&str, Vec<String>, Vec<String>)> = vec![
            (
                "pr-retarget",
                words(&["gh", "pr", "edit", "12", "--base", "main"]),
                words(&["glab", "mr", "update", "12", "--target-branch", "main"]),
            ),
            (
                "pr-ready",
                words(&["gh", "pr", "ready", "12"]),
                words(&["glab", "mr", "update", "12", "--ready"]),
            ),
            (
                "workflow-dispatch",
                words(&["gh", "workflow", "run", "ci.yml", "--ref", "feat"]),
                words(&["glab", "ci", "run", "--branch", "feat"]),
            ),
            (
                "run-watch",
                words(&["gh", "run", "watch", "77"]),
                words(&["glab", "ci", "status", "--branch", "feat"]),
            ),
            (
                "run-rerun-failed",
                words(&["gh", "run", "rerun", "77", "--failed"]),
                words(&["glab", "ci", "retry"]),
            ),
            (
                "full-suite-runs",
                words(&[
                    "gh",
                    "run",
                    "list",
                    "--commit",
                    &sha,
                    "--workflow",
                    "ci.yml",
                    "--json",
                    json,
                ]),
                ci_get.clone(),
            ),
            (
                "run-jobs",
                words(&["gh", "run", "view", "77", "--json", "jobs"]),
                ci_get,
            ),
            (
                "own-runs",
                words(&[
                    "gh",
                    "run",
                    "list",
                    "--commit",
                    &sha,
                    "--event",
                    "workflow_dispatch",
                    "--json",
                    own,
                ]),
                words(&["glab", "api", &format!("projects/:id/pipelines?sha={sha}")]),
            ),
        ];
        check(cases);
    }

    fn check(cases: Vec<(&str, Vec<String>, Vec<String>)>) {
        for (act, want_gh, want_gl) in cases {
            assert_eq!(
                command(&gh_det(), act, &p()).as_ref(),
                Ok(&want_gh),
                "gh {act}"
            );
            assert_eq!(
                command(&gl_det(), act, &p()).as_ref(),
                Ok(&want_gl),
                "glab {act}"
            );
        }
    }

    #[test]
    fn api_acts_take_no_hostname_on_the_default_hosts() {
        let main = Params {
            branch: s("main"),
            ..Params::default()
        };
        assert_eq!(
            command(&gh_det(), "merge-strategy", &Params::default()),
            Ok(words(&["gh", "api", "repos/{owner}/{repo}"]))
        );
        assert_eq!(
            command(&gl_det(), "required-checks", &main),
            Ok(words(&["glab", "api", "projects/:id"]))
        );
        let ghe = det(Kind::Github, Some("ghe.example.com"), Some("o/r"));
        let argv = command(&ghe, "protection", &main).expect("argv");
        assert_eq!(&argv[argv.len() - 2..], ["--hostname", "ghe.example.com"]);
    }

    #[test]
    fn issue_create_names_the_host() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("b.md");
        std::fs::write(&file, "text").expect("write");
        let file = file.to_string_lossy().into_owned();
        let ghe = det(Kind::Github, Some("ghe.example.com"), Some("o/r"));
        let by_file = Params {
            title: s("t"),
            body_file: Some(file.clone()),
            ..Params::default()
        };
        assert_eq!(
            command(&ghe, "issue-create", &by_file),
            Ok(words(&[
                "gh",
                "issue",
                "create",
                "-R",
                "ghe.example.com/o/r",
                "--title",
                "t",
                "--body-file",
                &file
            ]))
        );
        let gl = det(Kind::Gitlab, Some("gitlab.com"), Some("g/sub/p"));
        let by_text = Params {
            title: s("t"),
            body: s("text"),
            ..Params::default()
        };
        assert_eq!(
            command(&gl, "issue-create", &by_text),
            Ok(words(&[
                "glab",
                "issue",
                "create",
                "-R",
                "gitlab.com/g/sub/p",
                "--title",
                "t",
                "--description",
                "text"
            ]))
        );
        let other = Params {
            title: s("t"),
            body: s("x"),
            repo: s("other/r"),
            host: s("h.example.com"),
            ..Params::default()
        };
        assert_eq!(
            command(&gl, "issue-create", &other).expect("argv")[4],
            "h.example.com/other/r"
        );
        let no_title = Params {
            body: s("x"),
            ..Params::default()
        };
        assert!(command(&gl, "issue-create", &no_title).is_err());
    }

    #[test]
    fn pr_create_and_edit() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("body.md");
        std::fs::write(&file, "the body\n").expect("write");
        let file = file.to_string_lossy().into_owned();
        let kw = Params {
            branch: s("feat"),
            base: s("main"),
            title: s("feat: x"),
            body_file: Some(file.clone()),
            number: s("12"),
            ..Params::default()
        };
        assert_eq!(
            command(&gh_det(), "pr-create", &kw),
            Ok(words(&[
                "gh",
                "pr",
                "create",
                "--head",
                "feat",
                "--base",
                "main",
                "--title",
                "feat: x",
                "--body-file",
                &file
            ]))
        );
        assert_eq!(
            command(&gh_det(), "pr-edit-body", &kw),
            Ok(words(&[
                "gh",
                "pr",
                "edit",
                "12",
                "--title",
                "feat: x",
                "--body-file",
                &file
            ]))
        );
        assert_eq!(
            command(&gl_det(), "pr-create", &kw),
            Ok(words(&[
                "glab",
                "mr",
                "create",
                "--source-branch",
                "feat",
                "--target-branch",
                "main",
                "--title",
                "feat: x",
                "--yes",
                "--description",
                "the body\n"
            ]))
        );
        assert_eq!(
            command(&gl_det(), "pr-edit-body", &kw),
            Ok(words(&[
                "glab",
                "mr",
                "update",
                "12",
                "--title",
                "feat: x",
                "--description",
                "the body\n"
            ]))
        );
        let drafted = Params { draft: true, ..kw };
        let argv = command(&gh_det(), "pr-create", &drafted).expect("argv");
        assert_eq!(argv.last().map(String::as_str), Some("--draft"));
    }

    #[test]
    fn values_stay_single_argv_elements() {
        let nasty = "feat; rm -rf $HOME `x` $(y) 'q' \"d\"";
        let params = Params {
            workflow: s("ci.yml"),
            branch: s(nasty),
            ..Params::default()
        };
        assert_eq!(
            command(&gh_det(), "workflow-dispatch", &params),
            Ok(words(&["gh", "workflow", "run", "ci.yml", "--ref", nasty]))
        );
        assert_eq!(
            command(&gl_det(), "pr-view", &params).expect("argv")[3],
            nasty
        );
    }

    #[test]
    fn a_branch_name_is_one_encoded_segment_of_the_rules_request() {
        let slashed = Params {
            branch: s("feat/a#1%"),
            ..Params::default()
        };
        for act in ["protection", "required-checks"] {
            let argv = command(&gh_det(), act, &slashed).expect("argv");
            assert_eq!(
                argv.get(2).map(String::as_str),
                Some("repos/{owner}/{repo}/rules/branches/feat%2Fa%231%25")
            );
        }
    }

    #[test]
    fn errors() {
        let feat = Params {
            branch: s("feat"),
            ..Params::default()
        };
        assert!(command(&gh_det(), "no-such-act", &feat).is_err());
        assert!(command(&gh_det(), "workflow-dispatch", &feat).is_err());
        assert!(command(&det(Kind::None, None, None), "pr-view", &feat).is_err());
    }
}
