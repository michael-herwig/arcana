//! Where the inbox, ledger and reports live, and the refusals around them.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::Die;
use crate::git;
use crate::proc::{self, EnvFilter};
use crate::py::{py_strip, re, read_text, repr, splitlines};

/// The longest a `git rev-parse` may take.
const GIT_DEADLINE: std::time::Duration = std::time::Duration::from_secs(60);

/// Client config directories a retro home may not sit inside.
const CLIENT_DIRS: [&str; 19] = [
    ".claude",
    ".cursor",
    ".codex",
    ".github",
    ".gemini",
    ".opencode",
    ".kiro",
    ".junie",
    ".windsurf",
    ".zed",
    ".amp",
    ".cline",
    ".clinerules",
    ".goose",
    ".roo",
    ".continue",
    ".agent",
    ".vscode",
    ".idea",
];

const DEFAULT_HOME: &str = ".agents/retro/";

static HOME_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?m)^\s*-\s*Retro:\s*`([^`]+)`"));

/// The resolved locations of one run.
#[derive(Debug, Clone)]
pub(super) struct Paths {
    pub(super) main: PathBuf,
    pub(super) toplevel: PathBuf,
    /// Every worktree of the repository, `main` first.
    pub(super) trees: Vec<PathBuf>,
    pub(super) home: String,
    pub(super) inbox: PathBuf,
    pub(super) ledger: PathBuf,
    pub(super) reports: PathBuf,
}

/// `git rev-parse --show-toplevel` run in `cwd` itself, with the environment untouched, as
/// the Python does: a `git` earlier on `PATH` answers exactly the argv it was written for.
fn toplevel_of(cwd: &Path) -> Option<PathBuf> {
    let argv = ["git", "rev-parse", "--show-toplevel"];
    let ran = proc::run(&argv, Some(cwd), EnvFilter::default(), None, GIT_DEADLINE);
    (ran.present && ran.code == 0).then(|| git::native_path(py_strip(&ran.stdout)))
}

/// Every worktree git lists, the first being the main checkout; empty when git lists none.
fn listed_trees(toplevel: &Path) -> Vec<PathBuf> {
    let listed = git::run(toplevel, &["worktree", "list", "--porcelain"]).stdout;
    splitlines(&listed)
        .into_iter()
        .filter_map(|line| line.strip_prefix("worktree "))
        .map(git::native_path)
        .collect()
}

/// The retro home the nearest `hex.md` between `cwd` and `toplevel` names, else the default.
fn configured_home(cwd: &Path, toplevel: &Path) -> String {
    let mut ups: Vec<&Path> = cwd
        .ancestors()
        .filter(|d| *d == toplevel || d.starts_with(toplevel))
        .collect();
    if ups.is_empty() {
        ups.push(toplevel);
    }
    let memory = ups
        .iter()
        .map(|d| d.join(".agents").join("memory").join("hex.md"))
        .find(|p| p.is_file());
    memory
        .and_then(|p| read_text(&p).ok())
        .and_then(|text| HOME_RE.captures(&text).map(|c| c[1].to_owned()))
        .unwrap_or_else(|| DEFAULT_HOME.to_owned())
}

/// `PurePosixPath(home).parts` without the root: empty and `.` components drop out.
fn parts(home: &str) -> Vec<&str> {
    home.split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect()
}

fn is_symlink(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|meta| meta.file_type().is_symlink())
}

fn check_home(home: &str, parts: &[&str]) -> Result<(), Die> {
    if home.starts_with(['/', '~', '\\']) || parts.contains(&"..") {
        return Err(Die::env(format!(
            "unsafe retro home {}: absolute or contains ..",
            repr(home)
        )));
    }
    let lowered: Vec<String> = parts.iter().map(|p| p.to_lowercase()).collect();
    if lowered
        .iter()
        .any(|p| p == ".git" || CLIENT_DIRS.contains(&p.as_str()))
    {
        return Err(Die::env(format!(
            "unsafe retro home {}: inside a client config dir or .git",
            repr(home)
        )));
    }
    Ok(())
}

/// Resolves the paths from the working directory.
///
/// # Errors
/// Exit 3 outside a git work tree, for an unsafe home, or a symlink below
/// `<main>` or `<toplevel>` on the way to the inbox, ledger or reports.
pub(super) fn resolve(cwd: &Path) -> Result<Paths, Die> {
    let toplevel = toplevel_of(cwd).ok_or_else(|| Die::env("not a git work tree".to_owned()))?;
    let mut trees = listed_trees(&toplevel);
    let main = trees.first().cloned().unwrap_or_else(|| toplevel.clone());
    if trees.is_empty() {
        trees.push(toplevel.clone());
    }
    let home = configured_home(cwd, &toplevel);
    let parts = parts(&home);
    check_home(&home, &parts)?;
    // Only components below <main>/<toplevel>: /tmp -> /private/tmp and WSL mounts stay legal.
    for (base, rels) in [
        (&main, ["inbox/consumed", "inbox/rejected"]),
        (&toplevel, ["ledger", "reports"]),
    ] {
        for rel in rels {
            let mut path = base.clone();
            for part in parts.iter().copied().chain(rel.split('/')) {
                path.push(part);
                if is_symlink(&path) {
                    return Err(Die::env(format!(
                        "unsafe retro home: {} is a symlink",
                        path.display()
                    )));
                }
            }
        }
    }
    let under = |base: &Path, last: &str| {
        let mut path = base.to_path_buf();
        path.extend(&parts);
        path.push(last);
        path
    };
    Ok(Paths {
        inbox: under(&main, "inbox"),
        ledger: under(&toplevel, "ledger"),
        reports: under(&toplevel, "reports"),
        main,
        toplevel,
        trees,
        home,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_drop_empty_and_dot_components() {
        assert_eq!(parts("docs/retro/"), ["docs", "retro"]);
        assert_eq!(parts("./a//b/./"), ["a", "b"]);
        assert_eq!(parts("a/../b"), ["a", "..", "b"]);
    }

    #[test]
    fn unsafe_homes_are_refused_with_their_reason() {
        let code = |home: &str| check_home(home, &parts(home)).err().map(|d| d.msg);
        assert_eq!(code(".agents/retro/"), None);
        for home in ["/abs/", "~/x/", "\\\\share/", "a/../b/"] {
            assert!(code(home).is_some_and(|m| m.ends_with("absolute or contains ..")));
        }
        for home in [".Claude/rules/", ".git/x/", "x/.idea/y/"] {
            assert!(code(home).is_some_and(|m| m.ends_with("inside a client config dir or .git")));
        }
    }
}
