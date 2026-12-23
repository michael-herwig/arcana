//! The two edits `worktree` makes to a plan file: the `- Feature-branch:` line and the
//! `merged` Status cell of a reaped pipeline row (`hexlib/worktree.py`); and the plan file a
//! pipeline worktree belongs to.

use std::path::{Path, PathBuf};

use super::cmd::git;
use super::names::{plan_slug, recorded_feature};
use crate::plan::parse::clean;
use crate::plan::write::{read_exact, write_atomic};
use crate::py::{is_py_space, py_strip, resolve, splitlines};
use crate::state::homes::homes;
use crate::state::memory::find_memory;
use crate::state::plans::{pipeline_table, plan_status};

/// `str.splitlines(keepends=True)`: each line runs to the start of the next.
fn keep_lines(text: &str) -> Vec<String> {
    let starts: Vec<usize> = splitlines(text)
        .iter()
        .map(|l| l.as_ptr() as usize - text.as_ptr() as usize)
        .collect();
    starts
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let end = starts.get(i + 1).copied().unwrap_or(text.len());
            text.get(*s..end).unwrap_or_default().to_owned()
        })
        .collect()
}

fn split_eol(raw: &str) -> (&str, &str) {
    let body = raw.trim_end_matches(['\r', '\n']);
    (body, raw.get(body.len()..).unwrap_or_default())
}

/// Inserts `- Feature-branch: <name>` after the plan's `- State:` line; a recorded line is
/// never rewritten.
///
/// # Errors
/// No `- State:` line in the first 40 lines, or the write failed.
pub(crate) fn record_feature(plan: &Path, name: &str) -> Result<(), String> {
    let text = read_exact(plan);
    if recorded_feature(&text).is_some() {
        return Ok(());
    }
    let Some(line) = plan_status(&text).line else {
        return Err(
            "no `- State:` line in the first 40 lines; feature branch not recorded".to_owned(),
        );
    };
    let mut lines = keep_lines(&text);
    let Some(raw) = lines.get(line - 1).cloned() else {
        return Ok(());
    };
    let eol = match split_eol(&raw).1 {
        "" => "\n".to_owned(),
        e => e.to_owned(),
    };
    let mut first = raw.clone();
    if !raw.ends_with(['\n', '\r']) {
        first.push_str(&eol);
    }
    if let Some(slot) = lines.get_mut(line - 1) {
        *slot = first;
    }
    lines.insert(line, format!("- Feature-branch: {name}{eol}"));
    write_atomic(plan, &lines.concat())
}

/// The file in the git directory of the pipeline worktree `wt` that holds its plan's path; git
/// removes it with the worktree.
fn plan_note(wt: &Path) -> Option<PathBuf> {
    let out = git(wt, &["rev-parse", "--absolute-git-dir"]);
    out.success()
        .then(|| Path::new(py_strip(&out.stdout)).join("hex-plan"))
}

/// Notes `plan` as the plan of the pipeline worktree `wt`: a commit there reads this file, which
/// may lie outside the plans home, and not the worktree's own older copy.
///
/// # Errors
/// The note could not be written.
pub(super) fn remember_plan(wt: &Path, plan: &Path) -> Result<(), String> {
    let note = plan_note(wt).ok_or_else(|| format!("{} has no git directory", wt.display()))?;
    std::fs::write(&note, plan.to_string_lossy().as_bytes())
        .map_err(|e| format!("cannot write {}: {e}", note.display()))
}

/// The plan file with `slug` that the pipeline worktree `wt` belongs to: the noted one, else
/// the one in the plans home of `root`.
pub(super) fn plan_of(root: &Path, wt: &Path, slug: &str) -> Option<PathBuf> {
    plan_note(wt)
        .and_then(|note| std::fs::read_to_string(note).ok())
        .map(PathBuf::from)
        .filter(|p| plan_slug(p) == slug && p.is_file())
        .or_else(|| {
            let home = homes(find_memory(root).as_deref())
                .path(root, "plans")
                .unwrap_or_else(|| root.to_path_buf());
            plan_files(&home).into_iter().find(|p| plan_slug(p) == slug)
        })
}

/// The sorted `*.md` files of a plans home, dotfiles included (`Path.glob("*.md")`).
fn plan_files(home: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(home)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().ends_with(".md"))
        })
        .collect();
    files.sort();
    files
}

/// Sets the Status cell of the given pipeline rows to `merged`; the ids changed.
pub(crate) fn mark_merged(plan: &Path, pids: &[String]) -> Vec<String> {
    let file: PathBuf = resolve(plan);
    let text = read_exact(&file);
    let Some(table) = pipeline_table(&text) else {
        return Vec::new();
    };
    let Some(k) = table.columns.iter().position(|c| c == "Status") else {
        return Vec::new();
    };
    let mut lines = keep_lines(&text);
    let mut changed = Vec::new();
    for row in &table.rows {
        let pid = clean(row.get("Pipeline").unwrap_or(""));
        if !pids.contains(&pid) || clean(row.get("Status").unwrap_or("")).to_lowercase() == "merged"
        {
            continue;
        }
        let Some(raw) = lines.get(row.line - 1) else {
            continue;
        };
        let (body, eol) = split_eol(raw);
        let mut pipes = Vec::new();
        let mut prev = None;
        for (i, ch) in body.char_indices() {
            if ch == '|' && prev != Some('\\') {
                pipes.push(i);
            }
            prev = Some(ch);
        }
        if !body.trim_start_matches(is_py_space).starts_with('|') || pipes.len() <= k {
            continue;
        }
        let Some(start) = pipes.get(k).map(|p| p + 1) else {
            continue;
        };
        let end = pipes.get(k + 1).copied().unwrap_or(body.len());
        let old = body.get(start..end).unwrap_or_default();
        let new = if py_strip(old).is_empty() {
            " merged ".to_owned()
        } else {
            let kept_lead = old.len() - old.trim_start_matches(is_py_space).len();
            let kept_tail = old.trim_end_matches(is_py_space).len();
            let lead = old.get(..kept_lead).unwrap_or_default();
            let tail = old.get(kept_tail..).unwrap_or_default();
            format!("{lead}merged{tail}")
        };
        let rebuilt = format!(
            "{}{new}{}{eol}",
            body.get(..start).unwrap_or_default(),
            body.get(end..).unwrap_or_default()
        );
        if let Some(slot) = lines.get_mut(row.line - 1) {
            *slot = rebuilt;
        }
        changed.push(pid);
    }
    if !changed.is_empty() && write_atomic(&file, &lines.concat()).is_err() {
        return Vec::new();
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_files_lists_dotfile_plans_sorted() {
        let dir = tempfile::tempdir().expect("tempdir");
        for name in ["b.md", ".a.md", "c.txt", ".hidden"] {
            std::fs::write(dir.path().join(name), "").expect("seed");
        }
        let names: Vec<String> = plan_files(dir.path())
            .iter()
            .map(|p| p.file_name().expect("name").to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, [".a.md", "b.md"]);
    }

    #[test]
    fn keep_lines_keeps_every_terminator() {
        assert_eq!(keep_lines("a\r\nb\rc\nd"), ["a\r\n", "b\r", "c\n", "d"]);
    }

    #[test]
    fn a_status_cell_becomes_merged_with_its_padding() {
        let dir = std::env::temp_dir().join(format!("hex-planfile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let plan = dir.join("p.md");
        let text = "# P\n\n- State: executing\n\n| Pipeline | Status |\n|---|---|\n| P1 | pending |\n| P2 |  |\n";
        std::fs::write(&plan, text).expect("write plan");
        let ids = ["P1".to_owned(), "P2".to_owned()];
        assert_eq!(mark_merged(&plan, &ids), ids);
        let after = std::fs::read_to_string(&plan).expect("read plan");
        assert!(after.contains("| P1 | merged |\n") && after.contains("| P2 | merged |\n"));
        record_feature(&plan, "feat").expect("record");
        let after = std::fs::read_to_string(&plan).expect("read plan");
        assert!(after.contains("- State: executing\n- Feature-branch: feat\n"));
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }
}
