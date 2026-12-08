//! State: `hex.md` discovery and Pointers parsing.
//!
//! A `hex.md` that is not valid UTF-8 is treated as empty: no pointers and no
//! active-plan pointers, where the Python spine raises `UnicodeDecodeError`.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use crate::py::{is_py_space, py_strip, re, read_text, resolve, splitlines};

/// Where the swarm memory file lives, relative to a project root.
pub(crate) const MEMORY: &str = ".agents/memory/hex.md";

static BULLET_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^- +(\*\*)?([^:`]+?)(\*\*)?:(\*\*)?[\s\x1c-\x1f]*(.*)$"));
static HEADING_END_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^#{1,2}[\s\x1c-\x1f]"));

/// One `## Pointers` bullet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pointer {
    /// The label as written, trimmed.
    pub(crate) label: String,
    /// The label lower-cased with `*` and spaces stripped from both ends.
    pub(crate) key: String,
    /// The value, with indented continuation lines joined by single spaces.
    pub(crate) value: String,
    /// 1-based line of the bullet in the file.
    pub(crate) line: usize,
}

/// The nearest `.agents/memory/hex.md` at or above `start`.
#[must_use]
pub(crate) fn find_memory(start: &Path) -> Option<PathBuf> {
    resolve(start)
        .ancestors()
        .map(|dir| dir.join(MEMORY))
        .find(|file| file.is_file())
}

/// Lines of `## heading` up to the next `#` or `##` heading, with the 1-based
/// number of the first of them (`None` when the heading is absent).
#[must_use]
pub(crate) fn section<'a>(text: &'a str, heading: &str) -> (Vec<&'a str>, Option<usize>) {
    let lines = splitlines(text);
    // `^##\s+<heading>\s*$` as a scan: no regex to compile per call.
    let is_start = |line: &str| {
        line.strip_prefix("##")
            .is_some_and(|rest| rest.starts_with(is_py_space) && py_strip(rest) == heading)
    };
    let Some(at) = lines.iter().position(|line| is_start(line)) else {
        return (Vec::new(), None);
    };
    let body = lines
        .iter()
        .skip(at + 1)
        .take_while(|line| !HEADING_END_RE.is_match(line))
        .copied()
        .collect();
    (body, Some(at + 2))
}

/// `## Pointers` bullets: a `- Label: value` line at column 0, with indented
/// lines continuing it. Anything else is skipped.
#[must_use]
pub(crate) fn pointers(memory_path: Option<&Path>) -> Vec<Pointer> {
    let Some(path) = memory_path.filter(|path| path.is_file()) else {
        return Vec::new();
    };
    let Ok(text) = read_text(path) else {
        return Vec::new();
    };
    let (lines, first) = section(&text, "Pointers");
    let mut out: Vec<Pointer> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.starts_with([' ', '\t'])
            && !py_strip(line).is_empty()
            && let Some(last) = out.last_mut()
        {
            last.value.push(' ');
            last.value.push_str(py_strip(line));
            continue;
        }
        let Some(caps) = BULLET_RE.captures(line) else {
            continue;
        };
        let label = py_strip(caps.get(2).map_or("", |m| m.as_str()));
        out.push(Pointer {
            label: label.to_owned(),
            key: label.to_lowercase().trim_matches(['*', ' ']).to_owned(),
            value: py_strip(caps.get(5).map_or("", |m| m.as_str())).to_owned(),
            line: first.unwrap_or(0) + i,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory_file(body: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("hex.md");
        std::fs::write(&file, body).expect("write");
        (dir, file)
    }

    #[test]
    fn find_memory_searches_upward() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = resolve(dir.path());
        let deep = base.join("a").join("b");
        std::fs::create_dir_all(&deep).expect("mkdir");
        assert_eq!(find_memory(&deep), None);
        let file = base.join(MEMORY);
        std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
        std::fs::write(&file, "x").expect("write");
        assert_eq!(find_memory(&deep), Some(file));
    }

    #[test]
    fn section_stops_at_the_next_heading_and_reports_the_first_line() {
        let text = "# T\n\n##  Pointers  \n- a: b\n### sub\n- c: d\n## Next\n- e: f\n";
        assert_eq!(
            section(text, "Pointers"),
            (vec!["- a: b", "### sub", "- c: d"], Some(4))
        );
        assert_eq!(section(text, "Missing"), (Vec::new(), None));
        assert_eq!(
            section("## Pointers\n# Top\nx", "Pointers"),
            (Vec::new(), Some(2))
        );
    }

    #[test]
    fn pointers_parse_labels_continuations_and_line_numbers() {
        let (_dir, file) = memory_file(
            "# M\n\n## Pointers\n- **Plans:** `a/`\n  `b/` and\n\tmore\n   \n-   Spaced Label  : `s/`\n* Plans: `star/`\n- `t`: x\n    - nested\n- Goals:\n",
        );
        let got = pointers(Some(&file));
        let view: Vec<_> = got
            .iter()
            .map(|p| (p.label.as_str(), p.key.as_str(), p.value.as_str(), p.line))
            .collect();
        assert_eq!(
            view,
            [
                ("Plans", "plans", "`a/` `b/` and more", 4),
                ("Spaced Label", "spaced label", "`s/` - nested", 8),
                ("Goals", "goals", "", 12),
            ]
        );
    }

    #[test]
    fn pointers_of_a_missing_file_are_empty() {
        assert_eq!(pointers(None), Vec::new());
        assert_eq!(pointers(Some(Path::new("/no/such/hex.md"))), Vec::new());
    }
}
