//! Fixture builders several verb families share: plans, pipeline worktrees,
//! a local bare remote, forge CLI stubs and goal files.

use crate::fixture::Step;

/// Directory of plans in a fixture that sets no `Plans` pointer.
pub const PLANS: &str = ".agents/plans";

/// Where `hex worktree` puts pipeline worktrees by default, relative to the
/// fixture base (the repository is `repo/` there).
pub const WORKTREES_HOME: &str = "repo/.agents/worktrees";

/// One row of a plan's pipeline table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineRow {
    /// Pipeline id, for example `P1`.
    pub id: String,
    /// Expected files cell.
    pub files: String,
    /// Wave number.
    pub wave: u32,
    /// Depends-on cell; empty prints an em dash.
    pub depends_on: String,
    /// Status cell: `pending`, `merged`, `failed`.
    pub status: String,
}

impl PipelineRow {
    /// A pending row in wave 1 without dependencies.
    #[must_use]
    pub fn new(id: &str, files: &str) -> Self {
        Self {
            id: id.to_owned(),
            files: files.to_owned(),
            wave: 1,
            depends_on: String::new(),
            status: "pending".to_owned(),
        }
    }

    /// Wave and dependencies.
    #[must_use]
    pub fn after(mut self, wave: u32, depends_on: &str) -> Self {
        self.wave = wave;
        depends_on.clone_into(&mut self.depends_on);
        self
    }

    /// The status cell.
    #[must_use]
    pub fn with_status(mut self, status: &str) -> Self {
        status.clone_into(&mut self.status);
        self
    }
}

/// A plan with a `## Status` block (`State`, `Tier`, `Next`, `Updated`), a
/// pipeline table and a contract wave section; `wave_items` are the labels of
/// the wave's checkbox items, each with `Files: wave.rs`.
#[must_use]
pub fn plan_text(state: &str, rows: &[PipelineRow], wave_items: &[&str]) -> String {
    let header = format!(
        "# Plan\n\n## Status\n\n- State: {state}\n- Tier: high\n- Next: /hex-execute plan.md\n- Updated: 2026-12-01\n\n## Pipelines\n\n| Pipeline | Repo | Scope | Expected Files | Wave | Depends on | Marks | Status |\n|----------|------|-------|----------------|------|------------|-------|--------|\n"
    );
    let table = rows.iter().map(|row| {
        let depends = if row.depends_on.is_empty() {
            "—"
        } else {
            &row.depends_on
        };
        format!(
            "| {} | `.` | [Covers C-001] | `{}` | {} | {depends} | | {} |\n",
            row.id, row.files, row.wave, row.status
        )
    });
    let wave = if wave_items.is_empty() {
        String::new()
    } else {
        let items = wave_items
            .iter()
            .map(|label| format!("- [ ] **{label}:** stub\n  - Files: `wave.rs`\n"));
        format!(
            "\n### Contract wave\n\n{}\nCheck: `cargo check`\n",
            items.collect::<String>()
        )
    };
    let steps = rows.iter().map(|row| {
        format!(
            "- [ ] **Step {}.1:** work\n  - Files: `{}`\n",
            row.id, row.files
        )
    });
    [
        header,
        table.collect(),
        wave,
        "\n### Pipeline steps\n\n".to_owned(),
        steps.collect(),
    ]
    .concat()
}

/// `(path, content)` of plan `slug` below [`PLANS`], for a `commit` step.
#[must_use]
pub fn plan_file(slug: &str, content: &str) -> (String, String) {
    (format!("{PLANS}/{slug}.md"), content.to_owned())
}

/// A commit of `files` (path, content).
#[must_use]
pub fn commit_files(files: &[(String, String)]) -> Step {
    Step::Commit {
        message: "chore: fixture".to_owned(),
        files: files.to_vec(),
    }
}

/// The lower-case slug of a plan file stem or pipeline id: every run of
/// non-`[a-z0-9]` becomes one `-`, trimmed.
#[must_use]
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_ascii_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_owned()
}

/// One worktree per pipeline id on branch `hex/<plan slug>--<pipeline slug>`,
/// in directory `<home>/<pipeline slug>` below the fixture base. `home` is
/// [`WORKTREES_HOME`] for the default layout, or empty for siblings of `repo/`.
#[must_use]
pub fn pipeline_worktrees(plan: &str, ids: &[&str], home: &str) -> Vec<Step> {
    ids.iter()
        .map(|id| {
            let pipeline = slug(id);
            let dir = if home.is_empty() {
                pipeline.clone()
            } else {
                format!("{home}/{pipeline}")
            };
            Step::Worktree {
                path: dir,
                branch: Some(format!("hex/{}--{pipeline}", slug(plan))),
                lock: false,
                prunable: false,
            }
        })
        .collect()
}

/// A bare repository `origin.git` in the fixture base, added as remote
/// `origin`, with `branches` pushed (first one set as the remote's head).
#[must_use]
pub fn origin(branches: &[&str]) -> Step {
    Step::Origin {
        branches: branches.iter().map(|b| (*b).to_owned()).collect(),
    }
}

/// What a stub forge CLI prints and exits with for arguments that start with `args`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// Space-joined argument prefix, for example `pr view`.
    pub args: String,
    /// What the stub prints on stdout, verbatim.
    pub stdout: String,
    /// Exit code.
    pub code: i32,
}

impl Answer {
    /// Any prefix.
    #[must_use]
    pub fn new(args: &str, stdout: &str, code: i32) -> Self {
        Self {
            args: args.to_owned(),
            stdout: stdout.to_owned(),
            code,
        }
    }

    /// `gh auth status`: authenticated as `login`.
    #[must_use]
    pub fn gh_auth(login: &str) -> Self {
        Self::new(
            "auth status",
            &format!("Logged in to github.com account {login}\n"),
            0,
        )
    }

    /// `gh api repos/...`: the repository settings or the permissions answer `json`.
    #[must_use]
    pub fn gh_api(json: &str) -> Self {
        Self::new("api repos/", json, 0)
    }

    /// `gh pr view <ref> --json ...`: the pull request `json`.
    #[must_use]
    pub fn gh_pr_view(json: &str) -> Self {
        Self::new("pr view", json, 0)
    }

    /// `gh run list ...`: the CI runs `json`.
    #[must_use]
    pub fn gh_runs(json: &str) -> Self {
        Self::new("run list", json, 0)
    }

    /// `gh run view <id> --json jobs`: the jobs `json`.
    #[must_use]
    pub fn gh_jobs(json: &str) -> Self {
        Self::new("run view", json, 0)
    }
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// A stub forge CLI `name` (`gh` or `glab`) that answers by the first
/// [`Answer`] whose prefix its arguments start with, and otherwise exits 1
/// with a stderr line naming the arguments.
#[must_use]
pub fn forge_stub(name: &str, answers: &[Answer]) -> Step {
    let cases: String = answers
        .iter()
        .map(|answer| {
            [
                quote(&answer.args),
                "*) printf '%s' ".to_owned(),
                quote(&answer.stdout),
                format!("; exit {} ;;\n", answer.code),
            ]
            .concat()
        })
        .collect();
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in\n{cases}*) printf 'stub {name}: no answer for: %s\\n' \"$*\" >&2; exit 1 ;;\nesac\n"
    );
    Step::Stub {
        name: name.to_owned(),
        script,
    }
}

/// A goal file with a `Source:` line and a `## Definition of done` section;
/// each `(done, text)` is one checkbox.
#[must_use]
pub fn goal_text(source: &str, boxes: &[(bool, &str)]) -> String {
    let items: String = boxes
        .iter()
        .map(|(done, item)| ["- [", if *done { "x" } else { " " }, "] ", item, "\n"].concat())
        .collect();
    format!("# Goal\n\nSource: {source} · Updated: 2026-12-01\n\n## Definition of done\n\n{items}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_follow_the_python_rule() {
        assert_eq!(slug("plan_Eval Feature.md"), "plan-eval-feature-md");
        assert_eq!(slug("P1"), "p1");
        assert_eq!(slug("--a__b--"), "a-b");
    }

    #[test]
    fn a_stub_answers_by_prefix_and_quotes_its_output() {
        let Step::Stub { name, script } = forge_stub("gh", &[Answer::new("pr view", "it's\n", 0)])
        else {
            panic!("a stub step");
        };
        assert_eq!(name, "gh");
        assert!(script.contains("'pr view'*) printf '%s' 'it'\\''s\n'; exit 0 ;;"));
        assert!(script.ends_with("esac\n"));
    }

    #[test]
    fn a_plan_has_its_status_block_and_one_row_per_pipeline() {
        let rows = [
            PipelineRow::new("P1", "a.rs"),
            PipelineRow::new("P2", "b.rs")
                .after(2, "P1")
                .with_status("merged"),
        ];
        let text = plan_text("executing", &rows, &["Stubs"]);
        assert!(text.contains("- State: executing\n"));
        assert!(text.contains("| P2 | `.` | [Covers C-001] | `b.rs` | 2 | P1 | | merged |"));
        assert!(text.contains("### Contract wave\n\n- [ ] **Stubs:** stub"));
    }

    #[test]
    fn a_goal_file_lists_its_boxes_below_the_definition_of_done() {
        let text = goal_text("plans/x.md", &[(true, "a"), (false, "b")]);
        assert!(text.ends_with("## Definition of done\n\n- [x] a\n- [ ] b\n"));
    }
}
