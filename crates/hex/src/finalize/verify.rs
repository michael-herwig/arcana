//! `finalize verify-series`: the mechanical checks of a recomposed series.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde_json::{Value, json};

use super::common::{
    Res, Usage, armed_sha, cur_branch, detached, error, fix, halt_object, identity, recomposer, rev,
};
use crate::git;
use crate::proc::{self, EnvFilter};
use crate::py::{py_strip, re, repr, splitlines};
use crate::refs::{armed_ref, trunk};

static TREE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:[0-9a-f]{40}|[0-9a-f]{64})$"));
static FIXUP_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?:fixup!|squash!|amend!)|^(?:WIP|wip)\b"));
static TRAILER_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?im)^(Signed-off-by|Co-authored-by):\s*(.+?)\s*$"));

/// The stable patch id of `git diff a b`; `None` when the diff fails.
fn patch_id(root: &Path, a: &str, b: &str) -> Option<String> {
    let diff = git::run(root, &["diff", "--no-ext-diff", a, b]);
    if !diff.success() {
        return None;
    }
    let root = root.to_string_lossy();
    let ran = proc::run(
        &["git", "-C", &root, "patch-id", "--stable"],
        None,
        EnvFilter {
            remove: &[],
            set: &[],
        },
        Some(diff.stdout.as_bytes()),
        Duration::from_secs(60),
    );
    Some(
        ran.stdout
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_owned(),
    )
}

/// (author identity, message) of every commit in `range`.
fn commits(root: &Path, range: &str) -> Vec<(String, String)> {
    let out = git::run(root, &["log", "--format=%an <%ae>%x1f%B%x1e", range]);
    out.stdout
        .split('\x1e')
        .map(|rec| rec.trim_matches('\n'))
        .filter(|rec| !py_strip(rec).is_empty())
        .map(|rec| {
            let (who, msg) = rec.split_once('\x1f').unwrap_or((rec, ""));
            (py_strip(who).to_owned(), msg.to_owned())
        })
        .collect()
}

/// (lowercased kind, identity) of every sign-off and co-author trailer.
fn trailers(msg: &str) -> Vec<(String, String)> {
    TRAILER_RE
        .captures_iter(msg)
        .map(|m| (m[1].to_lowercase(), m[2].to_owned()))
        .collect()
}

/// A Python list of strings as `repr` prints it.
fn list_repr<'a>(items: impl IntoIterator<Item = &'a String>) -> String {
    let parts: Vec<String> = items.into_iter().map(|s| repr(s)).collect();
    format!("[{}]", parts.join(", "))
}

struct Checks(Vec<Value>);

impl Checks {
    fn add(&mut self, id: &str, passed: Option<bool>, warning: bool, detail: Option<String>) {
        let mut check = serde_json::Map::new();
        check.insert("id".into(), json!(id));
        check.insert("passed".into(), json!(passed));
        if warning && passed == Some(false) {
            check.insert("warning".into(), json!(true));
        }
        if let Some(text) = detail.filter(|d| !d.is_empty()) {
            check.insert("detail".into(), json!(text));
        }
        self.0.push(Value::Object(check));
    }
}

/// The revisions the checks compare.
struct Series<'a> {
    root: &'a Path,
    /// The target sha.
    target: &'a str,
    /// The armed ref's sha.
    armed: &'a str,
    /// `merge-base(target, armed)`.
    base: Option<String>,
}

impl Series<'_> {
    /// Commits of the original series, `merge-base..armed`.
    fn original(&self) -> Vec<(String, String)> {
        self.base.as_ref().map_or_else(Vec::new, |mb| {
            commits(self.root, &format!("{mb}..{}", self.armed))
        })
    }

    fn tree(&self, checks: &mut Checks, tree: Option<&str>) {
        let head_tree = git::run(self.root, &["rev-parse", "HEAD^{tree}"]);
        let tip = py_strip(&head_tree.stdout).to_owned();
        let detail = tree
            .filter(|t| tip != *t)
            .map(|t| format!("tip tree {tip}, expected {t}"));
        checks.add("tree", tree.map(|t| tip == t), false, detail);
    }

    fn diff(&self, checks: &mut Checks) {
        let Some(mb) = &self.base else {
            let detail = "no merge base between the target and the armed ref";
            checks.add("diff", None, false, Some(detail.to_owned()));
            return;
        };
        let moved = mb != self.target;
        let (a, b) = (
            patch_id(self.root, self.target, "HEAD"),
            patch_id(self.root, mb, self.armed),
        );
        let detail = (a != b).then(|| {
            format!(
                "patch-ids differ{}",
                if moved { " (the base moved)" } else { "" }
            )
        });
        checks.add("diff", Some(a.is_some() && a == b), moved, detail);
    }

    /// The author superset test; returns the original authors for the trailer check.
    fn authors(
        &self,
        checks: &mut Checks,
        original: &[(String, String)],
        new: &[(String, String)],
    ) -> BTreeSet<String> {
        let orig: BTreeSet<String> = original.iter().map(|(who, _)| who.clone()).collect();
        let mut derived: BTreeSet<String> = new.iter().map(|(who, _)| who.clone()).collect();
        for (_, msg) in new {
            derived.extend(
                trailers(msg)
                    .into_iter()
                    .filter(|(kind, _)| kind == "co-authored-by")
                    .map(|(_, who)| who),
            );
        }
        let me_cfg = recomposer(self.root);
        let missing: Vec<&String> = orig.difference(&derived).collect();
        let extra: Vec<&String> = derived
            .difference(&orig)
            .filter(|who| me_cfg.as_ref() != Some(*who))
            .collect();
        let ok = missing.is_empty() && extra.is_empty();
        let detail = (!ok).then(|| {
            format!(
                "missing: {}; unexpected: {}",
                list_repr(missing.iter().copied()),
                list_repr(extra.iter().copied())
            )
        });
        checks.add("authors", Some(ok), false, detail);
        orig
    }

    fn fixups(&self, checks: &mut Checks) {
        let log = git::run(
            self.root,
            &["log", "--format=%s", &format!("{}..HEAD", self.target)],
        );
        let bad: Vec<String> = splitlines(&log.stdout)
            .into_iter()
            .filter(|s| FIXUP_RE.is_match(s))
            .map(str::to_owned)
            .collect();
        let detail = (!bad.is_empty()).then(|| format!("subjects: {}", list_repr(&bad)));
        checks.add("no-fixups", Some(bad.is_empty()), false, detail);
    }

    /// Trailers copied verbatim from an original message whose identity this series does not derive.
    fn trailers(
        &self,
        checks: &mut Checks,
        original: &[(String, String)],
        new: &[(String, String)],
        authors: &BTreeSet<String>,
    ) {
        let orig_trailers: BTreeSet<(String, String)> =
            original.iter().flat_map(|(_, msg)| trailers(msg)).collect();
        let mut allowed = authors.clone();
        allowed.extend(identity(self.root));
        let copied: Vec<String> = new
            .iter()
            .flat_map(|(_, msg)| trailers(msg))
            .filter(|pair| orig_trailers.contains(pair) && !allowed.contains(&pair.1))
            .map(|(kind, who)| format!("{kind}: {who}"))
            .collect();
        let detail =
            (!copied.is_empty()).then(|| format!("copied verbatim: {}", list_repr(&copied)));
        checks.add("trailers", Some(copied.is_empty()), true, detail);
    }
}

/// The target sha: `--target`, else the fetched origin trunk.
fn target_sha(root: &Path, target: Option<&str>) -> Result<String, Usage> {
    if let Some(t) = target {
        return rev(root, t).ok_or_else(|| Usage(format!("--target {} does not resolve", repr(t))));
    }
    trunk(root, "origin")
        .and_then(|name| rev(root, &format!("refs/remotes/origin/{name}")))
        .ok_or_else(|| {
            Usage("no --target given and no fetched origin trunk to default to".to_owned())
        })
}

/// The halt of a missing armed ref.
fn not_armed(branch: &str, target: &str) -> Res {
    let name = armed_ref(branch);
    let name = name.strip_prefix("refs/heads/").unwrap_or(&name);
    let mut res = Res::new();
    res.insert("ok".into(), json!(false));
    res.insert("command".into(), json!("finalize verify-series"));
    res.insert("branch".into(), json!(branch));
    res.insert("target".into(), json!(target));
    res.insert("checks".into(), json!([{"id": "armed", "passed": false}]));
    res.insert("warnings".into(), json!([]));
    res.insert(
        "halt".into(),
        halt_object(
            "not-armed",
            error(&[&format!("no armed backup ref `{name}`: there is no original series to compare with.")]),
            fix(&["run the series check between the recompose and the inert rename, while the ref is armed."]),
        ),
    );
    res
}

/// Checks the recomposed series in `target..HEAD` against the armed ref.
///
/// # Errors
/// A bad `--target` or `--tree`, or no target to default to.
pub(super) fn verify_series(
    root: &Path,
    target: Option<&str>,
    tree: Option<&str>,
) -> Result<Res, Usage> {
    if let Some(t) = target
        && (t.is_empty() || t.starts_with('-'))
    {
        return Err(Usage(format!(
            "--target must be a revision, not {}",
            repr(t)
        )));
    }
    if tree.is_some_and(|t| !TREE_RE.is_match(t)) {
        return Err(Usage("--tree must be a full tree id".to_owned()));
    }
    let tsha = target_sha(root, target)?;
    let Some(branch) = cur_branch(root) else {
        return Ok(detached(
            "verify-series",
            "HEAD is detached: there is no branch to verify.",
            "git switch <branch>, then re-run.",
        ));
    };
    let Some(asha) = armed_sha(root, &branch) else {
        return Ok(not_armed(&branch, &tsha));
    };
    let base = git::run(root, &["merge-base", &tsha, &asha]);
    let series = Series {
        root,
        target: &tsha,
        armed: &asha,
        base: Some(py_strip(&base.stdout).to_owned()).filter(|m| !m.is_empty()),
    };
    let mut checks = Checks(vec![json!({"id": "armed", "passed": true})]);
    series.tree(&mut checks, tree);
    series.diff(&mut checks);
    let original = series.original();
    let new = commits(root, &format!("{tsha}..HEAD"));
    let authors = series.authors(&mut checks, &original, &new);
    series.fixups(&mut checks);
    series.trailers(&mut checks, &original, &new, &authors);

    let flag = |c: &Value, key: &str| c.get(key).is_some_and(|v| v.as_bool() == Some(true));
    let ok = !checks
        .0
        .iter()
        .any(|c| c.get("passed") == Some(&json!(false)) && !flag(c, "warning"));
    let warnings: Vec<Value> = checks
        .0
        .iter()
        .filter(|c| flag(c, "warning"))
        .filter_map(|c| c.get("id").cloned())
        .collect();
    let mut res = Res::new();
    res.insert("ok".into(), json!(ok));
    res.insert("command".into(), json!("finalize verify-series"));
    res.insert("branch".into(), json!(branch));
    res.insert("target".into(), json!(tsha));
    res.insert("armed".into(), json!(asha));
    res.insert("checks".into(), Value::Array(checks.0));
    res.insert("warnings".into(), Value::Array(warnings));
    Ok(res)
}
