//! `hex goal render`: the one paste that starts the loop, and the permissions it approves.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::Carrier;
use super::file::{self, CI_PATHS, GoalFile, ctl, dod, protected_set};
use super::permissions::Permissions;
use super::session::{Loops, is_live, project_doors};
use crate::cli::Ctx;
use crate::doctor::{guard_probe, installed_skill_file, settings_files};
use crate::embedded;
use crate::envelope::Outcome;
use crate::git;
use crate::invocation;
use crate::py::repr;
use crate::report::Refusal;
use crate::state::memory::section;

/// What `goal render` was asked for.
pub(super) struct Options<'a> {
    pub(super) goal: &'a str,
    pub(super) carrier: Carrier,
    pub(super) limit: i64,
    pub(super) branch: Option<&'a str>,
    pub(super) existing_pr: Option<&'a str>,
}

/// The branch name a goal file gets by default: its lowercased stem as a git-safe slug.
fn slug(rel: &str) -> String {
    let stem = Path::new(rel)
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().to_lowercase());
    let kept: String = stem
        .replace(['_', ' '], "-")
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-')
        .collect();
    kept.split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn branch_shape(branch: &str) -> bool {
    (1..=100).contains(&branch.chars().count())
        && branch
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'))
}

/// The branch to work on, refused unless it is a usable git branch name.
fn checked_branch(g: &GoalFile, o: &Options<'_>) -> Result<String, Refusal> {
    let branch = o
        .branch
        .map_or_else(|| format!("hex/{}", slug(&g.rel)), str::to_owned);
    if branch_shape(&branch)
        && git::run(&g.top, &["check-ref-format", "--branch", &branch]).success()
    {
        return Ok(branch);
    }
    Err(Refusal::new(
        format!("branch {} is not a usable branch name", repr(&branch)),
        "pass --branch with a valid git branch name",
    ))
}

/// Refuses a PR reference that is not plain one-line text.
fn check_pr(existing_pr: Option<&str>) -> Result<(), Refusal> {
    match existing_pr {
        Some(pr) if pr.is_empty() || ctl(pr) || pr.contains('"') => Err(Refusal::new(
            format!("--existing-pr {} is not a plain PR reference", repr(pr)),
            "pass the PR URL",
        )),
        _ => Ok(()),
    }
}

/// The existing CI paths the goal names and may not change, so the owner learns of them before the run.
fn blocked_ci(g: &GoalFile, freed: &[String]) -> Vec<&'static str> {
    let mut lines = dod(&g.text);
    lines.extend(section(&g.text, "Context").0);
    let named = lines.join("\n");
    CI_PATHS
        .iter()
        .copied()
        .filter(|e| named.contains(e.trim_end_matches('/')))
        .filter(|e| g.top.join(e.trim_end_matches('/')).exists())
        .filter(|e| !freed.iter().any(|f| f == e))
        .collect()
}

/// The pointer paste, without the carrier wrapper.
fn pointer_paste(o: &Options<'_>, rel: &str, branch: &str, rules: &str, renew: bool) -> String {
    let place = match o.existing_pr {
        Some(pr) => format!("on PR {pr}'s existing branch \"{branch}\" (switch to it; no new PR)"),
        None => format!("on branch \"{branch}\" (create it from the trunk or switch to it)"),
    };
    [
        format!(
            "Autonomous goal loop: work {rel} until its Definition of done holds, under the run rules in {rules}; both bind for the whole run."
        ),
        format!(
            "First, {place}, commit {rel}, then run: {} goal start {rel}{}",
            invocation::prefix(),
            if renew { " --renew" } else { "" }
        ),
        "I approve the permissions that command prints; the goal branch is the one named here. A later edit of the file grants nothing.".to_owned(),
    ]
    .join("\n")
}

/// Runs `hex goal render`.
pub(super) fn run(ctx: &Ctx, options: &Options<'_>) -> Outcome {
    render(ctx.root(), options).unwrap_or_else(|refusal| refusal.outcome("goal render"))
}

fn render(root: &Path, o: &Options<'_>) -> Result<Outcome, Refusal> {
    let g = file::load(root, o.goal)?;
    let branch = checked_branch(&g, o)?;
    check_pr(o.existing_pr)?;
    let permissions = Permissions::of(&g.text);
    permissions.check(&g, &project_doors(&g)?)?;
    let freed = permissions.ci(&g.top);
    protected_set(&g.top, &g.rel, &g.text, &freed)?;
    // Only the pasted prompt may replace the permissions of a loop that already runs.
    let renew = Loops::read(&g.top)?
        .named(&g.rel)
        .is_some_and(|(_, s)| is_live(s));
    if !embedded::exists(embedded::GOAL_PROMPT) {
        return Err(Refusal::new(
            format!("run rules {} missing", embedded::GOAL_PROMPT),
            "reinstall the hex skills",
        ));
    }
    let (carrier, source) = match o.carrier {
        Carrier::Auto if guard_probe(&settings_files(root)).armed => ("guard", "guard-armed"),
        Carrier::Auto => ("goal", "guard-not-armed"),
        Carrier::Guard => ("guard", "flag"),
        Carrier::Goal => ("goal", "flag"),
    };
    // The embedded name is the fallback: a session can only resolve a path that exists on disk.
    let rules = installed_skill_file(root, embedded::GOAL_PROMPT).map_or_else(
        || embedded::GOAL_PROMPT.to_owned(),
        // `resolve` makes the root verbatim on Windows; a pasted `\\?\` path reads oddly.
        |p| dunce::simplified(&p).display().to_string(),
    );
    let mut paste = pointer_paste(o, &g.rel, &branch, &rules, renew);
    if carrier == "goal" {
        paste = format!(
            "/goal {paste}\nDone when the latest `{} goal check {}` output in this transcript starts with the line DONE.",
            invocation::prefix(),
            g.rel
        );
    }
    let chars = paste.chars().count();
    if i64::try_from(chars).unwrap_or(i64::MAX) > o.limit {
        return Err(Refusal::new(
            format!("paste is {chars}/{} characters", o.limit),
            "shorten the goal path or the branch name; the paste is never cut",
        ));
    }
    // Recorded only once the paste is certain: a refused render approves nothing.
    permissions.record(&g)?;
    let approves = permissions.line();
    let notes: Vec<String> = blocked_ci(&g, &freed)
        .into_iter()
        .map(|path| {
            format!(
                "the goal names {path}, which stays protected; to allow it: /hex-loop {} \"may change {path}\"",
                g.rel
            )
        })
        .collect();
    let mut lines = vec![paste.clone(), format!("— {approves}")];
    lines.extend(notes.iter().map(|note| format!("— {note}")));
    lines.push(format!(
        "— {chars}/{} chars (counted) · carrier: {carrier}",
        o.limit
    ));
    let mut result = Map::new();
    for (key, value) in [
        ("ok", json!(true)),
        ("command", json!("goal render")),
        ("carrier", json!(carrier)),
        ("carrier_source", json!(source)),
        ("branch", json!(branch)),
        ("chars", json!(chars)),
        ("limit", json!(o.limit)),
        ("permissions", json!(approves)),
        ("notes", json!(notes)),
        ("paste", Value::from(paste)),
    ] {
        result.insert(key.to_owned(), value);
    }
    Ok(Outcome::envelope(result, lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slug_lowercases_joins_words_and_drops_other_characters() {
        assert_eq!(slug("dir/A  B--c_d!.md"), "a-b-c-d");
        assert_eq!(slug("goal.md"), "goal");
        assert_eq!(slug("--.md"), "");
    }

    #[test]
    fn a_branch_name_has_a_safe_shape() {
        assert!(branch_shape("hex/a-b.c_d"));
        assert!(!branch_shape(""));
        assert!(!branch_shape("a b"));
        assert!(!branch_shape(&"a".repeat(101)));
    }
}
