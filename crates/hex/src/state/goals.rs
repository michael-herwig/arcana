//! State: goal files and their checkboxes.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use super::homes::Homes;
use super::md_files;
use super::memory::section;
use crate::py::{py_strip, re, read_text, rel};

static SOURCE_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?m)^Source:[\s\x1c-\x1f]*(.+?)([\s\x1c-\x1f]+·[\s\x1c-\x1f]+|$)"));

/// One goal file; field order is the JSON key order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Goal {
    /// Project-relative path.
    pub(crate) path: String,
    /// The `Source:` value, `None` when absent.
    pub(crate) source: Option<String>,
    /// `- [x]` and `- [X]` lines of `## Definition of done`.
    pub(crate) done: usize,
    /// `- [ ]` lines of `## Definition of done`.
    pub(crate) open: usize,
}

/// Every `*.md` file of the goals home, by name. A file that cannot be read as
/// UTF-8 is skipped.
#[must_use]
pub(crate) fn goals(root: &Path, homes: &Homes) -> Vec<Goal> {
    let Some(home) = homes.path(root, "goals").filter(|home| home.is_dir()) else {
        return Vec::new();
    };
    let files = md_files(&home);
    files
        .iter()
        .filter_map(|file| {
            let text = read_text(file).ok()?;
            let source = SOURCE_RE
                .captures(&text)
                .and_then(|caps| caps.get(1))
                .map(|m| py_strip(m.as_str()).to_owned());
            let (body, _) = section(&text, "Definition of done");
            let count = |boxes: &[&str]| {
                body.iter()
                    .filter(|line| boxes.iter().any(|b| line.starts_with(b)))
                    .count()
            };
            Some(Goal {
                path: rel(root, file),
                source,
                done: count(&["- [x]", "- [X]"]),
                open: count(&["- [ ]"]),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::homes::homes;

    fn goals_of(files: &[(&str, &str)]) -> Vec<Goal> {
        let dir = tempfile::tempdir().expect("tempdir");
        let home = dir.path().join(".agents/goals");
        std::fs::create_dir_all(&home).expect("mkdir");
        for (name, text) in files {
            std::fs::write(home.join(name), text).expect("write");
        }
        goals(dir.path(), &homes(None))
    }

    #[test]
    fn counts_boxes_of_the_definition_of_done_only() {
        let got = goals_of(&[
            (
                "a.md",
                "Source: plans/x.md · Updated: 1\n\n## Definition of done\n\n- [x] a\n- [X] b\n- [ ] c\n  - [x] nested\n-  [ ] two spaces\n\n## Other\n- [x] out\n",
            ),
            ("b.md", "Source: s   \n- [x] loose\n"),
            (
                "c.md",
                "## Definition of done\n- [x] a\n### sub\n- [ ] b\n# H1\n- [x] c\n",
            ),
        ]);
        let view: Vec<_> = got
            .iter()
            .map(|g| (g.source.as_deref(), g.done, g.open))
            .collect();
        assert_eq!(
            view,
            [(Some("plans/x.md"), 2, 1), (Some("s"), 0, 0), (None, 1, 1)]
        );
    }
}
