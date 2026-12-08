//! Project state discovery, ported from `hexlib/state.py`.
//!
//! A plan, discussion or goal file, or a `hex.md`, that is not valid UTF-8 is
//! skipped without a message. The Python spine dies on it with a
//! `UnicodeDecodeError` traceback; the port keeps going on purpose, and that
//! traceback is not part of the parity contract.

pub(crate) mod discussions;
pub(crate) mod dossier;
pub(crate) mod goals;
pub(crate) mod homes;
pub(crate) mod memory;
pub(crate) mod plans;
pub(crate) mod worktrees;

use std::path::{Path, PathBuf};

use crate::git;
use crate::py::{endswith, resolve};

/// Every `*.md` file directly in `home`, sorted by path. An unreadable
/// directory lists nothing.
pub(crate) fn md_files(home: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(home) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|n| endswith(n, ".md"))
        })
        .map(|entry| entry.path())
        .filter(|file| file.is_file())
        .collect();
    files.sort();
    files
}

/// The directory holding `.agents/memory/hex.md`, else the nearest `.agents/`,
/// else the git top level, else `start`.
#[must_use]
pub(crate) fn project_root(start: &Path) -> PathBuf {
    let start = resolve(start);
    if let Some(root) = memory::find_memory(&start)
        .as_deref()
        .and_then(|file| file.ancestors().nth(3))
    {
        return root.to_path_buf();
    }
    let top = git::toplevel(&start);
    let top_real = top.as_deref().map(resolve);
    for dir in start.ancestors() {
        if dir.join(".agents").is_dir() {
            return dir.to_path_buf();
        }
        // Never adopt an `.agents/` above the git top level (for example one in $HOME).
        if top_real.as_deref() == Some(dir) {
            break;
        }
    }
    top_real.unwrap_or(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_root_prefers_memory_then_agents_then_git_then_start() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = resolve(dir.path());
        let deep = base.join("a").join("b");
        std::fs::create_dir_all(&deep).expect("mkdir");
        // An unusable `.git` file stops git's upward search, so no repository above
        // the temp dir can mark the tree; nothing does, so start itself is the root.
        std::fs::write(base.join(".git"), "gitdir: /no/such/gitdir\n").expect("write");
        assert_eq!(git::toplevel(&base), None);
        assert_eq!(project_root(&deep), deep);
        std::fs::create_dir(base.join("a").join(".agents")).expect("mkdir");
        assert_eq!(project_root(&deep), base.join("a"));
        let memory = base.join(".agents").join("memory");
        std::fs::create_dir_all(&memory).expect("mkdir");
        std::fs::write(memory.join("hex.md"), "# m\n").expect("write");
        assert_eq!(project_root(&deep), base);
    }

    #[test]
    fn md_files_lists_sorted_markdown_files_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        for name in ["b.md", "a.md", "c.txt", "D.MD"] {
            std::fs::write(dir.path().join(name), "x").expect("write");
        }
        std::fs::create_dir(dir.path().join("sub.md")).expect("mkdir");
        let names: Vec<_> = md_files(dir.path())
            .iter()
            .filter_map(|file| file.file_name()?.to_str().map(str::to_owned))
            .collect();
        assert_eq!(names, ["a.md", "b.md"]);
        assert_eq!(md_files(&dir.path().join("missing")), Vec::<PathBuf>::new());
    }

    #[test]
    fn project_root_stops_at_the_git_top_level() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = resolve(dir.path());
        let repo = base.join("repo");
        std::fs::create_dir_all(repo.join("sub")).expect("mkdir");
        assert!(git::run(&repo, &["init", "-q"]).success());
        // An `.agents/` above the top level is not adopted.
        std::fs::create_dir(base.join(".agents")).expect("mkdir");
        assert_eq!(project_root(&repo.join("sub")), resolve(&repo));
    }
}
