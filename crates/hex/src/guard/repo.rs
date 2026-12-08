//! Rule C and the push half of rule D: what the repository a git segment runs in
//! says about the segment, from lazily read facts (armed refs, current branch, default branch).

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use super::bounded::Session;
use super::gitargs::{MUTATE, PUSH_VALUE, REBASE_VALUE, flags, has_any, positionals};
use super::{Failure, Kind};
use crate::invocation;
use crate::py::py_strip;
use crate::state::worktrees::{RefKind, backup_refs};

/// An answer level and its reason.
pub(super) type Hit = (Kind, String);

/// The armed refs of a repository as `(branch, ref name)`.
type Armed = Vec<(String, String)>;

/// Bytes of a rebase `head-name` file the guard reads.
const HEAD_NAME_BYTES: u64 = 4096;

/// The git facts of one repository, each read once and only when a rule asks.
pub(super) struct Repo<'a> {
    dir: String,
    session: &'a Session,
    armed: Option<Armed>,
    current: Option<String>,
    current_read: bool,
    trunks: HashMap<String, Option<String>>,
}

impl<'a> Repo<'a> {
    pub(super) fn new(dir: &str, session: &'a Session) -> Self {
        Self {
            dir: dir.to_owned(),
            session,
            armed: None,
            current: None,
            current_read: false,
            trunks: HashMap::new(),
        }
    }

    fn git(&self, args: &[&str]) -> Result<crate::git::Output, Failure> {
        self.session.git(Path::new(&self.dir), args)
    }

    /// The armed refs, `(branch, ref name)` in ref order.
    fn armed(&mut self) -> Result<Armed, Failure> {
        if let Some(armed) = &self.armed {
            return Ok(armed.clone());
        }
        let refs = backup_refs(Path::new(&self.dir));
        self.session.check()?;
        let mut armed: Armed = Vec::new();
        for r in refs.into_iter().filter(|r| r.kind == RefKind::Armed) {
            let Some(branch) = r.branch else { continue };
            match armed.iter_mut().find(|(b, _)| *b == branch) {
                Some(slot) => slot.1 = r.name,
                None => armed.push((branch, r.name)),
            }
        }
        self.armed = Some(armed.clone());
        Ok(armed)
    }

    /// The checked-out branch, or the branch a rebase in progress is rewriting.
    fn cur(&mut self) -> Result<Option<String>, Failure> {
        if !self.current_read {
            self.current = self.head_name()?;
            self.current_read = true;
        }
        Ok(self.current.clone())
    }

    fn head_name(&self) -> Result<Option<String>, Failure> {
        let head = self.git(&["symbolic-ref", "--quiet", "--short", "HEAD"])?;
        let name = py_strip(&head.stdout);
        if head.success() && !name.is_empty() {
            return Ok(Some(name.to_owned()));
        }
        for part in ["rebase-merge", "rebase-apply"] {
            let out = self.git(&["rev-parse", "--git-path", part])?;
            let rel = py_strip(&out.stdout);
            let file = Path::new(&self.dir).join(rel).join("head-name");
            if !(out.success() && !rel.is_empty() && file.is_file()) {
                continue;
            }
            let mut bytes = Vec::new();
            std::fs::File::open(&file)
                .and_then(|f| f.take(HEAD_NAME_BYTES).read_to_end(&mut bytes))
                .map_err(|e| Failure::new(e.to_string()))?;
            let text = String::from_utf8_lossy(&bytes);
            if let Some(branch) = py_strip(&text).strip_prefix("refs/heads/") {
                return Ok(Some(branch.to_owned()));
            }
        }
        Ok(None)
    }

    fn short(&self, reference: &str) -> Result<String, Failure> {
        let out = self.git(&["rev-parse", "--short", &format!("refs/heads/{reference}")])?;
        let short = py_strip(&out.stdout);
        Ok(if short.is_empty() { "<sha>" } else { short }.to_owned())
    }

    /// The default branch for `remote`, as `hexlib/finalize.py` resolves it.
    fn trunk(&mut self, remote: &str) -> Result<Option<String>, Failure> {
        if let Some(known) = self.trunks.get(remote) {
            return Ok(known.clone());
        }
        let trunk = self.resolve_trunk(remote)?;
        self.trunks.insert(remote.to_owned(), trunk.clone());
        Ok(trunk)
    }

    fn resolve_trunk(&self, remote: &str) -> Result<Option<String>, Failure> {
        let prefix = format!("refs/remotes/{remote}/");
        let head = self.git(&["symbolic-ref", "--quiet", &format!("{prefix}HEAD")])?;
        if head.success()
            && let Some(name) = py_strip(&head.stdout).strip_prefix(&prefix)
        {
            return Ok(Some(name.to_owned()));
        }
        for name in ["main", "master"] {
            for reference in [format!("refs/heads/{name}"), format!("{prefix}{name}")] {
                if self
                    .git(&["rev-parse", "--verify", "--quiet", &reference])?
                    .success()
                {
                    return Ok(Some(name.to_owned()));
                }
            }
        }
        Ok(None)
    }

    /// The local branch a push or branch argument names: `HEAD` is the current one.
    fn resolve(&mut self, spec: &str) -> Result<Option<String>, Failure> {
        if spec == "HEAD" {
            return self.cur();
        }
        let name = spec.strip_prefix("refs/heads/").unwrap_or(spec);
        Ok((!name.is_empty()).then(|| name.to_owned()))
    }

    /// The deny reason for `sub` changing the armed `branch`.
    fn locked(&self, branch: &str, sub: &str, armed: &Armed) -> Result<String, Failure> {
        let name = armed
            .iter()
            .find(|(b, _)| b == branch)
            .map_or("", |(_, n)| n.as_str());
        let short = self.short(name)?;
        let prefix = invocation::prefix();
        Ok(format!(
            "hex-guard: `{branch}` is mid-finalize (armed ref `{name}`) and `git {sub}` would change it. \
             Re-enter /hex-finalize (its mutations go through `{prefix} finalize git -- ...`), or release the \
             lock with `git branch -m {name} backup/{branch}-{short}`."
        ))
    }
}

fn is_armed(armed: &Armed, branch: &str) -> bool {
    armed.iter().any(|(b, _)| b == branch)
}

/// Appends `branch` unless it is already there.
fn add(out: &mut Vec<String>, branch: &str) {
    if !out.iter().any(|b| b == branch) {
        out.push(branch.to_owned());
    }
}

/// The armed branches a [`MUTATE`] subcommand would move.
fn mutating(
    repo: &mut Repo<'_>,
    sub: &str,
    args: &[String],
    armed: &Armed,
) -> Result<Vec<String>, Failure> {
    let mut targets = vec![repo.cur()?];
    if sub == "rebase" {
        let pos = positionals(args, &REBASE_VALUE);
        targets.extend(pos.get(1).map(|p| Some((*p).to_owned())));
    }
    let mut out = Vec::new();
    for target in targets.iter().flatten().filter(|t| is_armed(armed, t)) {
        add(&mut out, target);
    }
    Ok(out)
}

/// The armed branches `git branch` would force, delete, rename or copy over.
fn branching(repo: &mut Repo<'_>, args: &[String], armed: &Armed) -> Result<Vec<String>, Failure> {
    let fl = flags(args);
    let names = positionals(args, &[]);
    let force = has_any(&fl, &["f", "D", "M", "C", "--force"]);
    let any = has_any(&fl, &["f", "D", "d", "M", "C", "--force", "--delete"]);
    // -f/--force alone moves only its first name; the second is a start point.
    let all = has_any(&fl, &["D", "d", "M", "C", "--delete"]);
    let hit: Vec<&str> = names
        .iter()
        .copied()
        .take(if all { names.len() } else { 1 })
        .collect();
    let mut out = Vec::new();
    for (branch, name) in armed {
        let by_ref = any && hit.contains(&name.as_str());
        let by_name = force
            && (hit.contains(&branch.as_str())
                || (fl.contains("M")
                    && names.len() == 1
                    && repo.cur()?.as_deref() == Some(branch.as_str())));
        if by_ref || by_name {
            add(&mut out, branch);
        }
    }
    Ok(out)
}

/// The armed branches `git update-ref` names, by branch ref or by armed ref.
fn updating(args: &[String], armed: &Armed) -> Vec<String> {
    let refs = positionals(args, &[]);
    let mut out = Vec::new();
    for (branch, name) in armed {
        if refs.contains(&format!("refs/heads/{branch}").as_str())
            || refs.contains(&format!("refs/heads/{name}").as_str())
        {
            add(&mut out, branch);
        }
    }
    out
}

/// The armed branches `checkout -B` or `switch -C` would reset.
fn switching(sub: &str, args: &[String], armed: &Armed) -> Vec<String> {
    let flag: &[&str] = if sub == "checkout" {
        &["-B"]
    } else {
        &["-C", "--force-create"]
    };
    let mut out = Vec::new();
    for (i, arg) in args.iter().enumerate() {
        let target = if flag.contains(&arg.as_str()) {
            args.get(i + 1).map(String::as_str)
        } else {
            arg.strip_prefix("--force-create=")
        };
        if let Some(target) = target.filter(|t| is_armed(armed, t)) {
            add(&mut out, target);
        }
    }
    out
}

/// What the repository says about one relevant git segment.
pub(super) fn eval(
    repo: &mut Repo<'_>,
    sub: &str,
    args: &[String],
    level: Kind,
) -> Result<Vec<Hit>, Failure> {
    let armed = repo.armed()?;
    if sub == "push" {
        return push(repo, args, &armed, level);
    }
    if armed.is_empty() {
        return Ok(Vec::new());
    }
    let branches = match sub {
        s if MUTATE.contains(&s) => mutating(repo, s, args, &armed)?,
        "branch" => branching(repo, args, &armed)?,
        "update-ref" => updating(args, &armed),
        "checkout" | "switch" => switching(sub, args, &armed),
        _ => Vec::new(),
    };
    branches
        .iter()
        .map(|b| Ok((Kind::Deny, repo.locked(b, sub, &armed)?)))
        .collect()
}

/// A remote name git would accept as a plain word; Python's `$` also allows one trailing newline.
fn plain_remote(remote: &str) -> bool {
    let word = remote.strip_suffix('\n').unwrap_or(remote);
    !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// A `git push` line split into its remote, refspecs and options.
struct Push {
    remote: Option<String>,
    sources: Vec<String>,
    destinations: Vec<String>,
    every: bool,
    bare: bool,
}

fn parse_push(args: &[String]) -> Push {
    let (mut options, mut pos, mut repo_opt) = (Vec::<&str>::new(), Vec::<&str>::new(), None);
    let mut i = 0;
    while let Some(arg) = args.get(i) {
        let a = arg.as_str();
        if PUSH_VALUE.contains(&a) {
            if a == "--repo"
                && let Some(value) = args.get(i + 1)
            {
                repo_opt = Some(value.as_str());
            }
            i += 2;
            continue;
        }
        if let Some(value) = a.strip_prefix("--repo=") {
            repo_opt = Some(value);
        }
        if a.starts_with('-') && a != "-" {
            options.push(a);
        } else {
            pos.push(a);
        }
        i += 1;
    }
    let repo_opt = repo_opt.filter(|r| !r.is_empty());
    let remote = repo_opt.or_else(|| pos.first().copied()).map(str::to_owned);
    let specs = if repo_opt.is_some() {
        &pos[..]
    } else {
        pos.get(1..).unwrap_or_default()
    };
    let delete = options.iter().any(|o| matches!(*o, "--delete" | "-d"));
    let mut every = options
        .iter()
        .any(|o| matches!(*o, "--all" | "--branches" | "--mirror"));
    let (mut sources, mut destinations) = (Vec::new(), Vec::new());
    for spec in specs {
        let s = spec.strip_prefix('+').unwrap_or(spec);
        if s == ":" {
            every = true;
        } else if delete {
            destinations.push(s.to_owned());
        } else if let Some((src, dst)) = s.split_once(':') {
            sources.push(src.to_owned());
            destinations.push(if dst.is_empty() { src } else { dst }.to_owned());
        } else {
            sources.push(s.to_owned());
            destinations.push(s.to_owned());
        }
    }
    Push {
        remote,
        sources,
        destinations,
        every,
        bare: specs.is_empty() && !options.contains(&"--tags"),
    }
}

/// Rule C for a push to an armed branch, and rule D for a push to the default branch.
fn push(
    repo: &mut Repo<'_>,
    args: &[String],
    armed: &Armed,
    level: Kind,
) -> Result<Vec<Hit>, Failure> {
    let p = parse_push(args);
    let mut hits = Vec::new();
    if !armed.is_empty() {
        let mut hit: Vec<String> = Vec::new();
        if p.every {
            hit.extend(armed.iter().map(|(b, _)| b.clone()));
        } else {
            for spec in p.sources.iter().chain(&p.destinations) {
                if let Some(b) = repo.resolve(spec)?.filter(|b| is_armed(armed, b)) {
                    add(&mut hit, &b);
                }
            }
        }
        if p.bare
            && let Some(cur) = repo.cur()?.filter(|c| is_armed(armed, c))
        {
            hit.push(cur);
        }
        let mut seen = Vec::new();
        for b in hit {
            add(&mut seen, &b);
        }
        for b in &seen {
            hits.push((Kind::Deny, repo.locked(b, "push", armed)?));
        }
    }
    let remote = p
        .remote
        .as_deref()
        .filter(|r| plain_remote(r))
        .unwrap_or("origin");
    if let Some(trunk) = repo.trunk(remote)?
        && (p.every
            || reaches(repo, &p.destinations, &trunk)?
            || (p.bare && repo.cur()?.as_deref() == Some(trunk.as_str())))
    {
        hits.push((
            level,
            format!(
                "hex-guard: `git push` reaches the default branch `{trunk}`; pushing the default \
                 branch and merging are the owner's acts."
            ),
        ));
    }
    Ok(hits)
}

/// Does any destination resolve to `trunk`?
fn reaches(repo: &mut Repo<'_>, destinations: &[String], trunk: &str) -> Result<bool, Failure> {
    let mut found = false;
    for d in destinations {
        found |= repo.resolve(d)?.as_deref() == Some(trunk);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn none() -> Vec<String> {
        Vec::new()
    }

    fn armed() -> Armed {
        vec![("feat".to_owned(), "backup/feat-pre-finalize".to_owned())]
    }

    #[test]
    fn plain_remote_allows_one_trailing_newline_like_python() {
        assert!(plain_remote("origin"));
        assert!(plain_remote("up-stream_1.x\n"));
        for no in ["", "\n", "a b", "a\n\n", "o/r", "é"] {
            assert!(!plain_remote(no), "{no:?}");
        }
    }

    #[test]
    fn a_push_line_splits_into_remote_refspecs_and_options() {
        let p = parse_push(&words(&["-u", "origin", "+a:b", "c", ":d", "e:"]));
        assert_eq!(p.remote.as_deref(), Some("origin"));
        assert_eq!(p.sources, ["a", "c", "", "e"]);
        assert_eq!(p.destinations, ["b", "c", "d", "e"]);
        assert!(!p.every && !p.bare);
        let p = parse_push(&words(&["--repo", "up", "x", "--tags"]));
        assert_eq!(p.remote.as_deref(), Some("up"));
        assert_eq!(p.destinations, ["x"]);
        let p = parse_push(&words(&["origin", ":", "-o", "k"]));
        assert!(p.every);
        let p = parse_push(&words(&["--delete", "origin", "a:b"]));
        assert_eq!(p.sources, Vec::<String>::new());
        assert_eq!(p.destinations, ["a:b"]);
        let p = parse_push(&words(&["--repo=r", "--tags"]));
        assert_eq!(p.remote.as_deref(), Some("r"));
        assert!(!p.bare);
        assert!(parse_push(&words(&["origin"])).bare);
        assert!(parse_push(&words(&["--mirror"])).every);
    }

    #[test]
    fn checkout_and_switch_name_the_branch_they_reset() {
        let a = armed();
        assert_eq!(switching("checkout", &words(&["-B", "feat"]), &a), ["feat"]);
        assert_eq!(
            switching("switch", &words(&["--force-create=feat"]), &a),
            ["feat"]
        );
        assert_eq!(
            switching("checkout", &words(&["--force-create=feat"]), &a),
            ["feat"]
        );
        assert_eq!(switching("checkout", &words(&["-C", "feat"]), &a), none());
        assert_eq!(switching("switch", &words(&["-C"]), &a), none());
        assert_eq!(switching("switch", &words(&["-C", "other"]), &a), none());
    }

    #[test]
    fn update_ref_names_the_branch_ref_or_the_armed_ref() {
        let a = armed();
        assert_eq!(updating(&words(&["refs/heads/feat", "x"]), &a), ["feat"]);
        assert_eq!(
            updating(&words(&["refs/heads/backup/feat-pre-finalize"]), &a),
            ["feat"]
        );
        assert_eq!(updating(&words(&["refs/heads/other"]), &a), none());
    }

    /// A repository with a detached HEAD, so only a rebase's `head-name` can name the branch.
    fn detached() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        for args in [
            &["init", "-q", "-b", "main"][..],
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "x",
            ],
            &["checkout", "-q", "--detach"],
        ] {
            let status = std::process::Command::new("git")
                .arg("-C")
                .arg(dir.path())
                .args(args)
                .status()
                .expect("git runs");
            assert!(status.success(), "{args:?}");
        }
        dir
    }

    fn rebase_state(part: &str, content: &str) -> tempfile::TempDir {
        let dir = detached();
        let state = dir.path().join(".git").join(part);
        std::fs::create_dir_all(&state).expect("mkdir");
        std::fs::write(state.join("head-name"), content).expect("write");
        dir
    }

    fn head_name_with(part: &str, content: &str) -> Result<Option<String>, Failure> {
        let dir = rebase_state(part, content);
        let session = Session::new(super::super::bounded::Budget::new(
            std::time::Duration::from_secs(10),
        ));
        let dir_text = dir.path().to_str().unwrap_or_default();
        Repo::new(dir_text, &session).head_name()
    }

    #[test]
    fn a_rebase_in_progress_names_the_branch_from_head_name() {
        assert_eq!(
            head_name_with("rebase-merge", "refs/heads/feat/x\n"),
            Ok(Some("feat/x".to_owned()))
        );
        assert_eq!(
            head_name_with("rebase-apply", "refs/heads/feat\n"),
            Ok(Some("feat".to_owned()))
        );
    }

    #[test]
    fn head_name_reads_at_most_4_kib_like_python() {
        let long = format!("refs/heads/{}", "a".repeat(5000));
        let want = "a".repeat(4096 - "refs/heads/".len());
        assert_eq!(head_name_with("rebase-merge", &long), Ok(Some(want)));
    }

    #[test]
    fn head_name_outside_refs_heads_names_no_branch() {
        assert_eq!(head_name_with("rebase-merge", "refs/tags/v1\n"), Ok(None));
        assert_eq!(head_name_with("rebase-merge", "feat\n"), Ok(None));
    }
}
