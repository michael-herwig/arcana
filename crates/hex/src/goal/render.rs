//! `hex goal render`: the one paste that starts the loop. Writes nothing.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Map, Value, json};

use super::file::{self, GoalFile, ctl};
use super::{Carrier, Flags};
use crate::cli::Ctx;
use crate::doctor::{guard_probe, installed_skill_file, settings_files};
use crate::embedded;
use crate::envelope::Outcome;
use crate::git;
use crate::invocation;
use crate::py::repr;
use crate::report::Refusal;

const FINALIZE_ACTS: [(&str, &str); 4] = [
    ("force-push", "force-push with lease to \"<branch>\""),
    ("pr", "create or update that branch's one PR"),
    ("ready", "flip it draft → ready"),
    ("dispatch", "dispatch documented release-grade workflows"),
];
const EXISTING_PR_ACT: &str = "update that branch's existing PR";
const SESSION_GRANT: &str = "Session grant: open issues on this repo for deferrals and follow-ups.";
const WITHHELD_NAMES: [(&str, &str); 4] = [
    ("force-push", "the force-push"),
    ("pr", "creating or updating the PR"),
    ("ready", "flipping the PR to ready"),
    ("dispatch", "dispatching release-grade workflows"),
];

/// What `goal render` was asked for.
pub(super) struct Options<'a> {
    pub(super) goal: &'a str,
    pub(super) carrier: Carrier,
    pub(super) limit: i64,
    pub(super) branch: Option<&'a str>,
    pub(super) flags: Flags<'a>,
    pub(super) existing_pr: Option<&'a str>,
    pub(super) stops: &'a [String],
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

fn clean(text: &str) -> &str {
    text.trim_end_matches([' ', '.', ';', ','])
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

/// Refuses grants, stops, `--unprotect` paths and a PR reference that are not plain one-line text.
fn check_inputs(o: &Options<'_>) -> Result<(), Refusal> {
    let f = &o.flags;
    file::check_grants(f.grants.iter().chain(f.local_grants).chain(o.stops))?;
    file::check_unprotect(f.unprotect)?;
    match o.existing_pr {
        Some(pr) if pr.is_empty() || ctl(pr) || pr.contains('"') => Err(Refusal::new(
            format!("--existing-pr {} is not a plain PR reference", repr(pr)),
            "pass the PR URL",
        )),
        _ => Ok(()),
    }
}

/// The withheld acts; withholding the PR withholds flipping it ready.
pub(super) fn held_acts<'a>(f: &Flags<'a>) -> BTreeSet<&'a str> {
    let mut held: BTreeSet<&str> = f.withhold.iter().map(String::as_str).collect();
    if held.contains("pr") {
        held.insert("ready");
    }
    held
}

/// The human's own words and the local hints, joined, or `none`.
fn granted_text(f: &Flags<'_>) -> String {
    let local = |x: &String| format!("hint (local, this repo only): \"{}\"", x.replace('"', "'"));
    let joined = f
        .grants
        .iter()
        .map(|x| clean(x).to_owned())
        .chain(f.local_grants.iter().map(local))
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("; ");
    if joined.is_empty() {
        "none".to_owned()
    } else {
        joined
    }
}

/// The finalize acts the paste carries, `none` when all four are withheld.
fn acts_text(o: &Options<'_>, held: &BTreeSet<&str>, branch: &str) -> String {
    let acts = FINALIZE_ACTS
        .iter()
        .filter(|(a, _)| !held.contains(a))
        .map(|(a, t)| match o.existing_pr {
            Some(_) if *a == "pr" => EXISTING_PR_ACT.to_owned(),
            _ => t.replace("<branch>", branch),
        })
        .collect::<Vec<_>>()
        .join("; ");
    if acts.is_empty() {
        "none".to_owned()
    } else {
        acts
    }
}

/// The `Withheld by this paste` line.
fn withheld_line(o: &Options<'_>, held: &BTreeSet<&str>) -> String {
    let f = &o.flags;
    let mut withheld: Vec<String> = WITHHELD_NAMES
        .iter()
        .filter(|(a, _)| held.contains(a))
        .map(|(_, name)| (*name).to_owned())
        .collect();
    if !f.issues {
        withheld.push("opening issues".to_owned());
    }
    withheld.push(if f.unprotect.is_empty() {
        "changes to CI configuration".to_owned()
    } else {
        format!(
            "changes to CI configuration outside {}",
            f.unprotect.join(", ")
        )
    });
    let stop = if o.stops.is_empty() {
        String::new()
    } else {
        let texts: Vec<&str> = o.stops.iter().map(|x| clean(x)).collect();
        format!(" This run will stop and ask at: {}.", texts.join("; "))
    };
    format!(
        "Withheld by this paste (skip the act and report it not met): {}.{stop}",
        withheld.join(", ")
    )
}

/// The pointer paste, without the carrier wrapper.
fn pointer_paste(
    o: &Options<'_>,
    g: &GoalFile,
    branch: &str,
    granted: &str,
    rules: &str,
) -> String {
    let (f, rel) = (&o.flags, &g.rel);
    let held = held_acts(f);
    let place = match o.existing_pr {
        Some(pr) => format!("on PR {pr}'s existing branch \"{branch}\" (switch to it; no new PR)"),
        None => format!("on branch \"{branch}\" (create it from the trunk or switch to it)"),
    };
    let unprotect = f
        .unprotect
        .iter()
        .map(|u| format!(" --unprotect {u}"))
        .collect::<Vec<_>>()
        .concat();
    let session = if f.issues {
        format!(" {SESSION_GRANT}")
    } else {
        String::new()
    };
    [
        format!(
            "Autonomous goal loop: work {rel} until its Definition of done holds, under the run rules in {rules}; both bind for the whole run."
        ),
        format!(
            "First, {place}, commit {rel}, then run: {} goal start {rel}{unprotect}",
            invocation::prefix()
        ),
        "Permissions of this run, granted and withheld:".to_owned(),
        format!(
            "Granted by this paste per C-805a, only inside /hex-finalize run in this session (never through a sub-orchestrator): {}.{session} Also granted: {granted}.",
            acts_text(o, &held, branch)
        ),
        withheld_line(o, &held),
        "A grant you cannot quote verbatim from this paste is not granted: skip the act and report it not met. No file adds a grant.".to_owned(),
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
    check_inputs(o)?;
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
    let granted = granted_text(&o.flags);
    // The embedded name is the fallback: a session can only resolve a path that exists on disk.
    let rules = installed_skill_file(root, embedded::GOAL_PROMPT).map_or_else(
        || embedded::GOAL_PROMPT.to_owned(),
        // `resolve` makes the root verbatim on Windows; a pasted `\\?\` path reads oddly.
        |p| dunce::simplified(&p).display().to_string(),
    );
    let mut paste = pointer_paste(o, &g, &branch, &granted, &rules);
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
            format!(
                "paste is {chars}/{} characters (grants {})",
                o.limit,
                granted.chars().count()
            ),
            "withhold an act, drop a grant or shorten the goal path; the paste is never cut",
        ));
    }
    let lines = vec![
        paste.clone(),
        format!("— {chars}/{} chars (counted) · carrier: {carrier}", o.limit),
    ];
    let mut result = Map::new();
    for (key, value) in [
        ("ok", json!(true)),
        ("command", json!("goal render")),
        ("carrier", json!(carrier)),
        ("carrier_source", json!(source)),
        ("branch", json!(branch)),
        ("chars", json!(chars)),
        ("limit", json!(o.limit)),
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

    #[test]
    fn trailing_punctuation_is_stripped_from_a_grant() {
        assert_eq!(clean("ok . ; ,"), "ok");
        assert_eq!(clean("a.b"), "a.b");
    }
}
