//! A `Depends on` token `<plan-slug>/<pipeline id>`: the pipeline of another plan it names, and
//! whether this plan's feature branch holds that pipeline's work.

use std::collections::HashMap;
use std::path::Path;

use super::graph::{GraphPipeline, read_graph};
use super::parse::Parsed;
use crate::git;
use crate::queue::ledger::plan_file;
use crate::worktree::graph::messages;
use crate::worktree::names::{pipeline_branch, plan_slug, slug};
use crate::worktree::steps::{self, StepCommit};

/// An external dependency that is not met.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unmet {
    pub(crate) token: String,
    pub(crate) why: String,
    /// The other plan's row says `failed`.
    pub(crate) failed: bool,
}

impl Unmet {
    /// Why `worktree add` and `brief` refuse the pipeline.
    pub(crate) fn refusal(&self) -> String {
        format!(
            "external dependency {} is not met: {}",
            self.token, self.why
        )
    }
}

/// The plan slug and pipeline `token` names for the plan file `plan`. The other plan is read
/// without looking up its own external tokens, so two plans that name each other end here.
fn target(root: &Path, plan: &Path, token: &str) -> Result<(String, GraphPipeline), String> {
    let (named, pid) = token.split_once('/').unwrap_or((token, ""));
    let wanted = slug(named);
    if wanted == plan_slug(plan) {
        return Err("it names this plan".to_owned());
    }
    let file =
        plan_file(root, named).ok_or_else(|| format!("no plan {wanted} in the plans home"))?;
    let other = read_graph(root, &file)
        .map_err(|invalid| format!("plan {wanted} does not read: {}", messages(&invalid.errors)))?;
    let pipeline = other.pipelines.into_iter().find(|p| p.id == pid);
    pipeline
        .map(|p| (plan_slug(&file), p))
        .ok_or_else(|| format!("plan {wanted} has no pipeline {pid}"))
}

/// The lint errors of the external tokens of `plan`, the file at `path`, as `(line, message)`.
pub(super) fn lint(root: &Path, path: &Path, plan: &Parsed) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for row in &plan.rows {
        for token in &row.external {
            if let Err(why) = target(root, path, token) {
                let message = format!("pipeline {} depends on {token}: {why}", row.id);
                found.push((row.line, message));
            }
        }
    }
    found
}

/// The external dependencies of one plan against one branch: its feature branch, or a pipeline
/// branch. Reads the branch's log once and each distinct token once.
pub(crate) struct External<'a> {
    root: &'a Path,
    plan: &'a Path,
    branch: &'a str,
    commits: Option<Vec<StepCommit>>,
    seen: HashMap<String, Option<Unmet>>,
}

impl<'a> External<'a> {
    pub(crate) fn new(root: &'a Path, plan: &'a Path, branch: &'a str) -> Self {
        Self {
            root,
            plan,
            branch,
            commits: None,
            seen: HashMap::new(),
        }
    }

    /// The tokens among `tokens` that the branch does not meet.
    pub(crate) fn unmet(&mut self, tokens: &[String]) -> Vec<Unmet> {
        tokens
            .iter()
            .filter_map(|token| {
                if let Some(known) = self.seen.get(token) {
                    return known.clone();
                }
                let found = self.evidence(token).err().map(|(why, failed)| Unmet {
                    token: token.clone(),
                    why,
                    failed,
                });
                self.seen.insert(token.clone(), found.clone());
                found
            })
            .collect()
    }

    /// Whether the branch holds the work of `token`: git evidence only, since the other plan's
    /// Status and State speak of its own feature branch. The error is `(why, failed)`.
    fn evidence(&mut self, token: &str) -> Result<(), (String, bool)> {
        let (root, feature) = (self.root, self.branch);
        let (other, pipeline) = target(root, self.plan, token).map_err(|why| (why, false))?;
        if pipeline.status == "failed" {
            return Err(("its row says failed".to_owned(), true));
        }
        let rev = |name: &str| {
            let commit = format!("{name}^{{commit}}");
            let out = git::run(root, &["rev-parse", "--verify", "--quiet", &commit]);
            out.success().then(|| out.stdout.trim().to_owned())
        };
        // `worktree add` creates a missing feature branch at HEAD, so HEAD stands in for it.
        let base = rev(&format!("refs/heads/{feature}"))
            .or_else(|| rev("HEAD"))
            .ok_or_else(|| (format!("{feature} does not resolve"), false))?;
        let branch = pipeline_branch(&other, &pipeline.id);
        if let Some(tip) = rev(&format!("refs/heads/{branch}"))
            && !git::run(root, &["merge-base", "--is-ancestor", &tip, &base]).success()
        {
            return Err((format!("branch {branch} is not in {feature}"), false));
        }
        let commits = self.commits.get_or_insert_with(|| {
            let log = |args: &[&str]| {
                let mut full = vec!["log"];
                full.extend_from_slice(args);
                let out = git::run(root, &full);
                out.success().then_some(out.stdout)
            };
            steps::read(&log, &[&base]).unwrap_or_default()
        });
        let missing: Vec<&str> = pipeline
            .steps
            .iter()
            .filter(|step| {
                !commits
                    .iter()
                    .any(|c| c.step == **step && c.plan.as_deref() == Some(other.as_str()))
            })
            .map(String::as_str)
            .collect();
        if missing.is_empty() {
            Ok(())
        } else {
            let why = format!("step(s) {} not committed in {feature}", missing.join(", "));
            Err((why, false))
        }
    }
}
