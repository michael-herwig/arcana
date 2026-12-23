//! `review partition`: split the diff into per-seat inputs (`review.py` `cmd_partition`).

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::gitio::{put, review_dir, top, write_refusal};
use super::ident::shown;
use super::range::{DiffFile, Range};
use crate::py;
use crate::report::Refusal;
use crate::state::dossier::bounded;

/// The arguments of `review partition`.
pub(super) struct Opts<'a> {
    pub(super) head: Option<&'a str>,
    pub(super) worktree: bool,
    pub(super) base: &'a str,
    pub(super) seats: &'a [String],
}

/// Longest seat name, in characters.
const SEAT_MAX: usize = 41;

/// True for `[a-z0-9][a-z0-9-]{0,40}`.
fn seat_ok(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && name.chars().count() <= SEAT_MAX
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// A glob and every form with a `/**/` collapsed to `/` (so `src/**/x.py` also matches `src/x.py`).
fn glob_forms(glob: &str) -> HashSet<String> {
    let mut forms = HashSet::new();
    let mut todo = vec![glob.to_owned()];
    while let Some(cur) = todo.pop() {
        if forms.contains(&cur) {
            continue;
        }
        if let Some(rest) = cur.strip_prefix("**/") {
            todo.push(rest.to_owned());
        }
        for (at, _) in cur.match_indices("/**/") {
            let (head, tail) = cur.split_at(at);
            todo.push(format!(
                "{head}{}",
                tail.strip_prefix("/**").unwrap_or(tail)
            ));
        }
        forms.insert(cur);
    }
    forms
}

/// True when any glob, or any collapsed form of it, matches `path`.
fn glob_hit(path: &str, globs: &[String]) -> bool {
    globs
        .iter()
        .any(|g| glob_forms(g).iter().any(|f| py::fnmatchcase(path, f)))
}

/// Sorted, listed paths of a file set (`shown`: an odd path is listed with `?`).
fn paths_of<'a>(files: impl IntoIterator<Item = &'a DiffFile>) -> Vec<String> {
    let mut paths: Vec<String> = files.into_iter().map(|f| shown(&f.path)).collect();
    paths.sort();
    paths.dedup();
    paths
}

/// Where the inputs of one run are written, and the untracked files left out of them.
struct Emitter<'a> {
    dir: &'a Path,
    skipped: &'a [(String, String)],
}

impl Emitter<'_> {
    /// Writes `<name>/diff.patch` and `<name>/files.txt`; returns the entry a result lists.
    fn emit(
        &self,
        name: &str,
        subset: &[&DiffFile],
        patch: &str,
        globs: &[String],
    ) -> Result<Value, Refusal> {
        let paths = paths_of(subset.iter().copied());
        let mut listed: Vec<&(String, String)> = self.skipped.iter().collect();
        listed.sort_by_key(|(p, _)| shown(p));
        let mut files = paths.join("\n");
        if !paths.is_empty() {
            files.push('\n');
        }
        for (path, why) in listed {
            if globs.is_empty() || glob_hit(path, globs) {
                files.push_str(&["# not shown: ", &shown(path), " (", why, ")\n"].concat());
            }
        }
        let dir = self.dir.join(name);
        let (diff, list) = (dir.join("diff.patch"), dir.join("files.txt"));
        put(&diff, patch.as_bytes()).map_err(|e| write_refusal(&e, &diff))?;
        put(&list, files.as_bytes()).map_err(|e| write_refusal(&e, &list))?;
        let lines: usize = subset.iter().map(|f| f.ins + f.del).sum();
        Ok(json!({
            "name": name,
            "diff": diff.to_string_lossy(),
            "files": list.to_string_lossy(),
            "file_count": paths.len(),
            "lines": lines,
        }))
    }
}

/// Removes earlier seats and strays from the run directory; `gates.json` and writes in flight (dotfiles) stay.
fn sweep(run_dir: &Path, keep: &HashSet<&str>) -> io::Result<()> {
    for entry in std::fs::read_dir(run_dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if keep.contains(name.as_str()) || name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            // an unremovable stray is left, as `ignore_errors` leaves it
            std::fs::remove_dir_all(&path).ok();
        } else if let Err(e) = std::fs::remove_file(&path)
            && e.kind() != io::ErrorKind::NotFound
        {
            return Err(e);
        }
    }
    Ok(())
}

/// The seats of `--seat NAME[=GLOB,GLOB]` arguments, in order.
fn parse_seats(specs: &[String]) -> Result<Vec<(String, Vec<String>)>, Refusal> {
    let mut seats: Vec<(String, Vec<String>)> = Vec::new();
    for spec in specs {
        let (name, globs) = spec.split_once('=').unwrap_or((spec, ""));
        if !seat_ok(name) || name == "full" {
            return Err(Refusal::new(
                format!("{} is not a valid seat name", bounded(name)),
                "use 1-41 characters of a-z 0-9 - starting with a letter or digit; `full` is reserved",
            ));
        }
        if seats.iter().any(|(seen, _)| seen == name) {
            return Err(Refusal::new(
                format!("seat {name} is given twice"),
                "name each seat once and give all its globs there: --seat NAME=GLOB,GLOB",
            ));
        }
        let globs = globs
            .split(',')
            .filter(|g| !g.is_empty())
            .map(str::to_owned)
            .collect();
        seats.push((name.to_owned(), globs));
    }
    Ok(seats)
}

/// Writes the per-seat inputs of the range and lists them.
///
/// # Errors
/// A refusal for a bad or repeated seat name, a bad revision, or a write that failed.
pub(super) fn partition(root: &Path, opts: &Opts<'_>) -> Result<Map<String, Value>, Refusal> {
    let top = top(root)?;
    let seats = parse_seats(opts.seats)?;
    let rng = Range::make(&top, opts.worktree, opts.head, opts.base)?;
    let files = rng.files()?;
    let skipped = rng.skipped()?;
    let run_dir: PathBuf = review_dir(&top)?.join("runs").join(rng.name());
    std::fs::create_dir_all(&run_dir).map_err(|e| write_refusal(&e, &run_dir))?;
    let emitter = Emitter {
        dir: &run_dir,
        skipped: &skipped,
    };
    let all: Vec<&DiffFile> = files.iter().collect();
    let mut full = emitter.emit("full", &all, &rng.patch()?, &[])?;
    if let Some(entry) = full.as_object_mut() {
        // `remove` swaps the last key into the gap, which would reorder the entry.
        entry.shift_remove("name");
    }
    let mut out_seats = Vec::new();
    let (mut empty, mut claimed) = (Vec::new(), HashSet::new());
    for (name, globs) in &seats {
        let sub: Vec<&DiffFile> = if globs.is_empty() {
            all.clone()
        } else {
            all.iter()
                .copied()
                .filter(|f| glob_hit(&f.new, globs) || glob_hit(&f.old, globs))
                .collect()
        };
        claimed.extend(sub.iter().map(|f| f.path.as_str()));
        let chunks: String = sub.iter().map(|f| f.chunk.as_str()).collect();
        out_seats.push(emitter.emit(name, &sub, &chunks, globs)?);
        if sub.is_empty() {
            empty.push(name.as_str());
        }
    }
    let mut keep: HashSet<&str> = HashSet::from(["full", "gates.json"]);
    keep.extend(seats.iter().map(|(n, _)| n.as_str()));
    sweep(&run_dir, &keep).map_err(|e| write_refusal(&e, &run_dir))?;
    let mut res = Map::new();
    res.insert("ok".to_owned(), json!(true));
    res.insert("command".to_owned(), json!("review partition"));
    res.insert("run_dir".to_owned(), json!(run_dir.to_string_lossy()));
    res.insert("full".to_owned(), full);
    res.insert("seats".to_owned(), Value::Array(out_seats));
    res.insert("empty".to_owned(), json!(empty));
    if !seats.is_empty() && seats.iter().all(|(_, g)| !g.is_empty()) {
        let rest = files.iter().filter(|f| !claimed.contains(f.path.as_str()));
        res.insert("unassigned".to_owned(), json!(paths_of(rest)));
    }
    if !skipped.is_empty() {
        res.insert("skipped".to_owned(), Value::Array(rng.skipped_json()?));
    }
    Ok(res)
}

/// The text lines of a partition result.
pub(super) fn partition_lines(res: &Map<String, Value>) -> Vec<String> {
    let text = |v: &Value, k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let number = |v: &Value, k: &str| v.get(k).and_then(Value::as_u64).unwrap_or_default();
    let counts = |v: &Value| {
        format!(
            "{} files, {} lines",
            number(v, "file_count"),
            number(v, "lines")
        )
    };
    let list = |k: &str| -> Vec<String> {
        let items = res.get(k).and_then(Value::as_array);
        items
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    };
    let mut out = vec![format!(
        "run dir: {}",
        res.get("run_dir")
            .and_then(Value::as_str)
            .unwrap_or_default()
    )];
    if let Some(full) = res.get("full") {
        out.push(format!("full: {}", counts(full)));
    }
    for seat in res
        .get("seats")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        out.push(format!("{}: {}", text(seat, "name"), counts(seat)));
    }
    let (empty, unassigned) = (list("empty"), list("unassigned"));
    if !empty.is_empty() {
        out.push(format!("empty: {}", empty.join(", ")));
    }
    if !unassigned.is_empty() {
        out.push(format!("unassigned: {}", unassigned.join(", ")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::testutil::{commit, init, put as write};

    fn forms(glob: &str) -> Vec<String> {
        let mut all: Vec<String> = glob_forms(glob).into_iter().collect();
        all.sort();
        all
    }

    #[test]
    fn a_double_star_segment_may_match_no_directory() {
        assert_eq!(forms("src/**/x.py"), ["src/**/x.py", "src/x.py"]);
        assert_eq!(forms("**/*.md"), ["**/*.md", "*.md"]);
        assert_eq!(
            forms("a/**/b/**/c"),
            ["a/**/b/**/c", "a/**/b/c", "a/b/**/c", "a/b/c"]
        );
        assert!(glob_hit("src/x.py", &["src/**/x.py".to_owned()]));
        assert!(glob_hit("README.md", &["**/*.md".to_owned()]));
        assert!(!glob_hit("src/y.py", &["src/**/x.py".to_owned()]));
    }

    #[test]
    fn a_seat_name_is_short_and_plain() {
        for good in ["a", "0", "a-b-9", &"a".repeat(41)] {
            assert!(seat_ok(good), "{good}");
        }
        for bad in ["", "-a", "A", "a_b", "é", &"a".repeat(42)] {
            assert!(!seat_ok(bad), "{bad}");
        }
        let specs = ["full".to_owned()];
        assert!(parse_seats(&specs).is_err());
        let specs = ["a=x".to_owned(), "a".to_owned()];
        assert_eq!(
            parse_seats(&specs).expect_err("twice").error,
            "seat a is given twice"
        );
        let specs = ["a=x,,y".to_owned(), "b=".to_owned()];
        let seats = parse_seats(&specs).expect("seats");
        assert_eq!(seats[0].1, ["x", "y"]);
        assert_eq!(seats[1].1.len(), 0);
    }

    #[test]
    fn seats_get_their_files_and_a_rerun_drops_the_old_ones() {
        let dir = init();
        write(dir.path(), "README.md", "r\n");
        let base = commit(dir.path(), "r");
        write(dir.path(), "src/a.py", "a\nb\n");
        write(dir.path(), "docs/d.md", "d\n");
        commit(dir.path(), "more");
        let seats = ["code=src/**".to_owned(), "none=zzz/**".to_owned()];
        let opts = Opts {
            head: None,
            worktree: false,
            base: &base,
            seats: &seats,
        };
        let res = partition(dir.path(), &opts).expect("partition");
        assert_eq!(res["full"]["file_count"], json!(2));
        assert_eq!(res["full"]["lines"], json!(3));
        assert_eq!(res["seats"][0]["file_count"], json!(1));
        assert_eq!(res["empty"], json!(["none"]));
        assert_eq!(res["unassigned"], json!(["docs/d.md"]));
        let run = PathBuf::from(res["run_dir"].as_str().expect("run dir"));
        let files = std::fs::read_to_string(run.join("code/files.txt")).expect("files.txt");
        assert_eq!(files, "src/a.py\n");
        let lines = partition_lines(&res);
        assert_eq!(lines[1], "full: 2 files, 3 lines");
        assert_eq!(lines[2], "code: 1 files, 2 lines");
        assert_eq!(&lines[4..], ["empty: none", "unassigned: docs/d.md"]);
        let only = ["code=src/**".to_owned()];
        let opts = Opts {
            head: None,
            worktree: false,
            base: &base,
            seats: &only,
        };
        partition(dir.path(), &opts).expect("rerun");
        assert!(!run.join("none").exists());
        assert!(run.join("code").is_dir());
    }
}
