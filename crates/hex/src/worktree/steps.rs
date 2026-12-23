//! The step commits of a history: which step each one finished, and of which plan.
//!
//! A step commit carries `Hex-Step: <id>` and `Hex-Plan: <plan path>`. Step ids repeat across
//! plans, so a step is done for a plan only when the commit names that plan. A commit of an older
//! version names none; it belongs to the plan whose pipeline branch carried it, and to no plan
//! when nothing shows that branch.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::names::plan_slug;
use crate::py::re;

/// The commit trailer that marks a step done.
pub(crate) const STEP_TRAILER: &str = "Hex-Step";
/// The commit trailer that names the step's plan.
pub(crate) const PLAN_TRAILER: &str = "Hex-Plan";

/// A pipeline branch named inside a merge subject; group 1 the plan slug.
static NAMED_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"\bhex/([a-z0-9]+(?:-[a-z0-9]+)*)--[a-z0-9]"));

/// One step a commit finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StepCommit {
    pub(crate) sha: String,
    pub(crate) step: String,
    /// The slug of the plan; `None` when nothing names one plan.
    pub(crate) plan: Option<String>,
    /// The trunk holds the commit; only [`settle`] knows.
    pub(crate) landed: bool,
}

/// A plan's `Hex-Plan:` value: its repo-relative path, else its slug when the path lies outside
/// the repository or holds a character the trailer cannot carry.
pub(super) fn plan_value(rel: &str, slug: &str) -> String {
    let plain =
        !Path::new(rel).is_absolute() && !rel.contains(|c: char| c == ':' || c.is_control());
    if plain { rel } else { slug }.to_owned()
}

/// The slug of the plan a `Hex-Plan:` value names. `<remote>:<path>` names a plan of another
/// repository; it stays whole, and no slug equals it.
fn plan_key(value: &str) -> String {
    if value.contains(':') {
        value.to_owned()
    } else {
        plan_slug(Path::new(value))
    }
}

/// The step commits `revs` reach, newest first. `log` runs `git log` with the given arguments and
/// answers `None` when git fails.
pub(crate) fn read(
    log: &dyn Fn(&[&str]) -> Option<String>,
    revs: &[&str],
) -> Option<Vec<StepCommit>> {
    let format = format!(
        "--format=%x01%H%x00%(trailers:key={STEP_TRAILER},valueonly)%x00%(trailers:key={PLAN_TRAILER},valueonly)"
    );
    let mut args = vec![format.as_str()];
    args.extend(revs);
    let out = log(&args)?;
    Some(out.split('\x01').flat_map(parse).collect())
}

fn parse(record: &str) -> Vec<StepCommit> {
    let mut fields = record.split('\0');
    let sha = fields.next().unwrap_or_default().trim();
    let values = |field: Option<&str>| -> Vec<String> {
        let lines = field.unwrap_or_default().lines().map(str::trim);
        lines.filter(|v| !v.is_empty()).map(str::to_owned).collect()
    };
    let steps = values(fields.next());
    let mut plans: Vec<String> = values(fields.next()).iter().map(|v| plan_key(v)).collect();
    plans.dedup();
    // Two plans on one commit (a squash by hand) do not say which step is whose.
    let plan = match plans.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    };
    steps
        .into_iter()
        .map(|step| StepCommit {
            sha: sha.to_owned(),
            step,
            plan: plan.clone(),
            landed: false,
        })
        .collect()
}

/// Finds the plan of each commit that names none, from the branch that carried it: `trunks` and
/// then `tips` (commit ids) are read in order, a tip with a plan is that plan's pipeline branch,
/// and a merge whose subject names one plan's pipeline branch brought that plan's commits.
pub(crate) fn settle(
    log: &dyn Fn(&[&str]) -> Option<String>,
    commits: &mut [StepCommit],
    trunks: &[String],
    tips: &[(String, Option<&str>)],
) {
    let mut args = vec!["--format=%H%x09%P%x09%s"];
    args.extend(trunks.iter().map(String::as_str));
    args.extend(tips.iter().map(|(sha, _)| sha.as_str()));
    let Some(history) = log(&args) else {
        return;
    };
    let trunks: Vec<&str> = trunks.iter().map(String::as_str).collect();
    let tips: Vec<(&str, Option<&str>)> = tips.iter().map(|(s, p)| (s.as_str(), *p)).collect();
    let carried = Walk::of(&history, &trunks, &tips).seen;
    for c in commits.iter_mut().filter(|c| c.plan.is_none()) {
        if let Some((plan, landed)) = carried.get(c.sha.as_str()) {
            c.plan = plan.map(str::to_owned);
            c.landed = *landed;
        }
    }
}

/// A commit and the plan of the branch it was merged from.
type Side<'a> = (&'a str, Option<&'a str>);

/// The plan whose branch carried each commit, and whether the trunk holds the commit.
struct Walk<'a> {
    /// Per commit, its parents and subject.
    commits: HashMap<&'a str, (Vec<&'a str>, &'a str)>,
    seen: HashMap<&'a str, (Option<&'a str>, bool)>,
}

impl<'a> Walk<'a> {
    /// The trunks own all they reach. Then every tip owns its first-parent line down to a line
    /// an earlier one owns, so a pipeline branch keeps its commits after its merge. What is left
    /// came in through merges, and the innermost one says from where.
    fn of(history: &'a str, trunks: &[&'a str], tips: &[Side<'a>]) -> Self {
        let commits = history
            .lines()
            .filter_map(|line| {
                let mut fields = line.splitn(3, '\t');
                let sha = fields.next()?;
                let parents = fields.next()?.split(' ').filter(|p| !p.is_empty());
                Some((sha, (parents.collect(), fields.next().unwrap_or_default())))
            })
            .collect();
        let mut walk = Self {
            commits,
            seen: HashMap::new(),
        };
        for trunk in trunks {
            walk.merged(vec![(trunk, None)], true);
        }
        let sides: Vec<_> = tips.iter().map(|tip| walk.line(*tip, false)).collect();
        for side in sides {
            walk.merged(side, false);
        }
        walk
    }

    /// Gives the first-parent line of a side to its plan; returns what its merges brought,
    /// newest first.
    fn line(&mut self, (from, plan): Side<'a>, landed: bool) -> Vec<Side<'a>> {
        let mut sides = Vec::new();
        let mut next = Some(from);
        while let Some(sha) = next.filter(|sha| !self.seen.contains_key(sha)) {
            let Some((parents, subject)) = self.commits.get(sha) else {
                break;
            };
            self.seen.insert(sha, (plan, landed));
            let side = named_plan(subject).or(plan);
            sides.extend(parents.iter().skip(1).rev().map(|p| (*p, side)));
            next = parents.first().copied();
        }
        sides
    }

    /// Walks the sides, the oldest merge first: what it brought is settled before a newer
    /// merge, whose side may hold the same commits, is read.
    fn merged(&mut self, mut sides: Vec<Side<'a>>, landed: bool) {
        while let Some(side) = sides.pop() {
            sides.extend(self.line(side, landed));
        }
    }
}

/// The one plan slug the pipeline branches in a merge subject name, before ` into `.
fn named_plan(subject: &str) -> Option<&str> {
    let merged = subject.split(" into ").next().unwrap_or_default();
    let mut slugs = NAMED_RE
        .captures_iter(merged)
        .filter_map(|c| c.get(1))
        .map(|m| m.as_str());
    let first = slugs.next()?;
    slugs.all(|s| s == first).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plans<'a>(
        history: &'a str,
        trunks: &[&'a str],
        tips: &[Side<'a>],
    ) -> Vec<(&'a str, Option<&'a str>)> {
        let mut out: Vec<_> = Walk::of(history, trunks, tips)
            .seen
            .into_iter()
            .map(|(sha, (plan, _))| (sha, plan))
            .collect();
        out.sort_unstable();
        out
    }

    #[test]
    fn a_value_names_a_plan_by_its_path_and_a_remote_one_never_matches() {
        assert_eq!(plan_key("docs/plan_x.md"), "plan-x");
        assert_eq!(plan_key("plan-x"), "plan-x");
        assert_eq!(plan_key("acme:docs/plan_x.md"), "acme:docs/plan_x.md");
        assert_eq!(plan_value("docs/plan_x.md", "plan-x"), "docs/plan_x.md");
        assert_eq!(plan_value("/home/me/plan_x.md", "plan-x"), "plan-x");
        assert_eq!(plan_value("a:b/plan_x.md", "plan-x"), "plan-x");
    }

    #[test]
    fn a_commit_carries_every_step_and_at_most_one_plan() {
        let log = |_: &[&str]| {
            Some("\x01a1\0P1.1\nP1.2\n\0docs/plan_x.md\n\n\x01b2\0\0\n\x01c3\0P1\n\0p.md\nq.md\n\n\x01d4\0P2\n\0\n".to_owned())
        };
        let got: Vec<_> = read(&log, &[])
            .expect("git answers")
            .into_iter()
            .map(|c| (c.sha, c.step, c.plan))
            .collect();
        let row = |sha: &str, step: &str, plan: Option<&str>| {
            (sha.to_owned(), step.to_owned(), plan.map(str::to_owned))
        };
        assert_eq!(
            got,
            [
                row("a1", "P1.1", Some("plan-x")),
                row("a1", "P1.2", Some("plan-x")),
                row("c3", "P1", None),
                row("d4", "P2", None),
            ]
        );
    }

    // m2 merges b1 (plan b), m1 merges a2-a1 (plan a); b1 started at m1.
    const HISTORY: &str = "m2\tm1 b1\tMerge branch 'hex/b--p1' into feat\n\
        b1\tm1\tb work\n\
        m1\tr a2\tmerge(P1): hex/a--p1\n\
        a2\ta1\ta work\n\
        a1\tr\ta work\n\
        r\t\troot\n";

    #[test]
    fn a_merge_gives_its_side_to_the_branch_it_names() {
        let want = [
            ("a1", Some("a")),
            ("a2", Some("a")),
            ("b1", Some("b")),
            ("m1", None),
            ("m2", None),
            ("r", None),
        ];
        assert_eq!(plans(HISTORY, &[], &[("m2", None)]), want);
    }

    #[test]
    fn a_branch_owns_only_what_the_earlier_lines_do_not_hold() {
        let got = plans(HISTORY, &[], &[("m1", None), ("b1", Some("b"))]);
        assert_eq!(got[2], ("b1", Some("b")));
        assert_eq!(got[4], ("r", None));
        let unnamed = HISTORY.replace("merge(P1): hex/a--p1", "merge(P1)");
        let got = plans(&unnamed, &[], &[("m1", None), ("b1", Some("b"))]);
        assert_eq!(got[0], ("a1", None), "nothing says whose it is");
    }

    #[test]
    fn a_pipeline_branch_keeps_its_commits_after_a_merge_that_names_nothing() {
        let unnamed = HISTORY.replace("merge(P1): hex/a--p1", "merge(P1)");
        let own = [("m2", None), ("a2", Some("a"))];
        assert_eq!(plans(&unnamed, &[], &own)[0], ("a1", Some("a")));
        assert_eq!(plans(&unnamed, &["m1"], &own)[0], ("a1", None));
        // The next pipeline of the plan sits on the merged one's commits.
        let next = format!("a3\ta2\tmore a work\n{unnamed}");
        let own = [("m2", None), ("a3", Some("a"))];
        assert_eq!(plans(&next, &[], &own)[0], ("a1", Some("a")));
    }

    #[test]
    fn the_innermost_merge_wins_and_the_target_of_a_merge_is_no_evidence() {
        let history = "o\tr t\tMerge branch 'hex/goal--track' into hex/goal\n\
            t\tr a1\tMerge branch 'hex/a--p1' into hex/goal--track\n\
            a1\tr\tx\nr\t\troot\n";
        assert_eq!(plans(history, &[], &[("o", None)])[0], ("a1", Some("a")));
        assert_eq!(named_plan("Merge branch 'main' into hex/a--p1"), None);
        assert_eq!(
            named_plan("Merge branches 'hex/a--p1' and 'hex/b--p1'"),
            None
        );
        assert_eq!(
            named_plan("Merge branches 'hex/a--p1' and 'hex/a--p2'"),
            Some("a")
        );
    }
}
