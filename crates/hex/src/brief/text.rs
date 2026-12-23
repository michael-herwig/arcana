//! Plan excerpts and the narrowest test command of a step's brief.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use crate::py::{is_py_space, py_strip, re, shlex_quote};

static ID_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\b[CS]-\d+\b"));
static WAVE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(#{2,6})\s+Contract wave\b"));
static HEAD_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(#{1,6})\s"));
static PACKAGE_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r#"(?ms)^\[package\][^\[]*?^name\s*=\s*"([^"]+)""#));
static TEST_FILE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(^|/)(test_[^/]*|[^/]*_test)\.py$"));

fn lstrip(line: &str) -> &str {
    line.trim_start_matches(is_py_space)
}

fn indent(line: &str) -> usize {
    line.chars().count() - lstrip(line).chars().count()
}

/// The `C-`/`S-` ids named in `text`, in order.
pub(super) fn ids_of(text: &str) -> Vec<String> {
    ID_RE
        .find_iter(text)
        .map(|m| m.as_str().to_owned())
        .collect()
}

/// Line `i` plus everything indented deeper; fenced code is kept whole.
fn block(lines: &[&str], i: usize) -> Vec<String> {
    let Some(&first) = lines.get(i) else {
        return Vec::new();
    };
    let ind = indent(first);
    let mut out = vec![first.to_owned()];
    let mut fence = false;
    for ln in lines.iter().skip(i + 1) {
        if lstrip(ln).starts_with("```") {
            fence = !fence;
            out.push((*ln).to_owned());
            continue;
        }
        if !fence && !py_strip(ln).is_empty() && indent(ln) <= ind {
            break;
        }
        out.push((*ln).to_owned());
    }
    while out.last().is_some_and(|l| py_strip(l).is_empty()) {
        out.pop();
    }
    out
}

/// The plan's definition line (and block) of each id in `ids`.
pub(super) fn contracts(lines: &[&str], ids: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for cid in ids {
        let row = re(&format!(r"^\|\s*{}\s*\|", regex::escape(cid)));
        for (i, ln) in lines.iter().enumerate() {
            let head = lstrip(ln);
            if ln.contains(&format!("**{cid}**")) && head.starts_with(['-', '*']) {
                out.extend(block(lines, i));
                break;
            }
            if head.starts_with('|') && row.is_match(py_strip(ln)) {
                out.push((*ln).to_owned());
                break;
            }
        }
    }
    out
}

/// The step block at the 1-based `line`.
pub(super) fn step_block(lines: &[&str], line: usize) -> Vec<String> {
    if line == 0 || line > lines.len() {
        return Vec::new();
    }
    block(lines, line - 1)
}

/// The `Contract wave` section: its heading to the next heading of the same or a higher level.
pub(super) fn wave_section(lines: &[&str]) -> Vec<String> {
    section(lines, &WAVE_RE)
}

/// The section headed by the pipeline `id`, such as `### P1 — the parser`.
pub(super) fn pipeline_section(lines: &[&str], id: &str) -> Vec<String> {
    let head = format!(
        r"^(#{{2,6}})\s+\**(?:Pipeline\s+)?{}(?:[^\w.-]|$)",
        regex::escape(id)
    );
    let mut out = section(lines, &re(&head));
    while out.last().is_some_and(|l| py_strip(l).is_empty()) {
        out.pop();
    }
    out
}

/// The first section whose heading matches `head`, whose group 1 is the heading's marks.
fn section(lines: &[&str], head: &Regex) -> Vec<String> {
    for (i, ln) in lines.iter().enumerate() {
        let Some(m) = head.captures(ln) else {
            continue;
        };
        let depth = m.get(1).map_or(0, |g| g.as_str().len());
        let mut out = vec![(*ln).to_owned()];
        let mut fence = false;
        for ln2 in lines.iter().skip(i + 1) {
            fence ^= lstrip(ln2).starts_with("```");
            if let Some(m2) = HEAD_RE.captures(ln2)
                && !fence
                && m2.get(1).map_or(0, |g| g.as_str().len()) <= depth
            {
                break;
            }
            out.push((*ln2).to_owned());
        }
        return out;
    }
    Vec::new()
}

fn cargo_name(manifest: &Path) -> Option<String> {
    let text = std::fs::read_to_string(manifest).ok()?;
    PACKAGE_RE.captures(&text).map(|c| c[1].to_owned())
}

/// `str(PurePath(f).parent)`: `.` components and repeated slashes drop, a leading `//` (exactly two) stays.
fn pure_parent(f: &str) -> String {
    let lead = if f.starts_with("//") && !f.starts_with("///") {
        "//"
    } else if f.starts_with('/') {
        "/"
    } else {
        ""
    };
    let mut parts: Vec<&str> = f
        .split('/')
        .filter(|c| !c.is_empty() && *c != ".")
        .collect();
    parts.pop();
    if parts.is_empty() {
        return if lead.is_empty() {
            ".".to_owned()
        } else {
            lead.to_owned()
        };
    }
    format!("{lead}{}", parts.join("/"))
}

/// The narrowest test command for a step's files, addressed to the worktree by path.
pub(super) fn test_command(
    wt: &Path,
    files: &[String],
    jobs: Option<i64>,
    check: Option<&str>,
) -> Option<String> {
    let j = jobs.map_or_else(String::new, |n| format!(" -j {n}"));
    let manifest = shlex_quote(&wt.join("Cargo.toml").to_string_lossy());
    if let Some(cmd) = check.filter(|c| !c.is_empty()) {
        let mut cmd = cmd.to_owned();
        if cmd.starts_with("cargo ") && !cmd.contains("--manifest-path") {
            let (head, rest) = cmd.split_once(' ').unwrap_or((&cmd, ""));
            let (sub, rest) = rest.split_once(' ').unwrap_or((rest, ""));
            cmd = format!("{head} {sub} --manifest-path {manifest} {rest}{j}");
        }
        return Some(py_strip(&cmd).to_owned());
    }
    let mut pkgs: Vec<String> = Vec::new();
    for f in files {
        let mut d: PathBuf = wt.join(f).parent().map_or_default(Path::to_path_buf);
        loop {
            if let Some(name) =
                cargo_name(&d.join("Cargo.toml")).filter(|_| d.join("Cargo.toml").is_file())
            {
                if !pkgs.contains(&name) {
                    pkgs.push(name);
                }
                break;
            }
            if d == wt || !d.ancestors().skip(1).any(|a| a == wt) {
                break;
            }
            d.pop();
        }
    }
    if !pkgs.is_empty() {
        let list: Vec<String> = pkgs.iter().map(|p| format!("-p {p}")).collect();
        return Some(format!(
            "cargo test --manifest-path {manifest} {}{j}",
            list.join(" ")
        ));
    }
    if wt.join("go.mod").is_file() {
        let mut dirs: Vec<String> = files.iter().map(|f| pure_parent(f)).collect();
        dirs.sort();
        dirs.dedup();
        let targets: Vec<String> = dirs
            .iter()
            .map(|d| {
                if d == "." {
                    "./...".to_owned()
                } else {
                    format!("./{d}/...")
                }
            })
            .collect();
        return Some(format!(
            "go -C {} test {}",
            shlex_quote(&wt.to_string_lossy()),
            targets.join(" ")
        ));
    }
    let tests: Vec<&String> = files.iter().filter(|f| TEST_FILE_RE.is_match(f)).collect();
    if !tests.is_empty() || wt.join("pyproject.toml").is_file() {
        let targets = if tests.is_empty() {
            shlex_quote(&wt.to_string_lossy())
        } else {
            tests
                .iter()
                .map(|t| shlex_quote(&wt.join(t).to_string_lossy()))
                .collect::<Vec<_>>()
                .join(" ")
        };
        return Some(format!("python3 -m pytest -q {targets}"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pure_parent_follows_purepath() {
        let got = |f: &str| pure_parent(f);
        assert_eq!(got("./a/x1.go"), "a");
        assert_eq!(got("a//b/x.go"), "a/b");
        assert_eq!(got("a/./b/x.go"), "a/b");
        assert_eq!(got("x.go"), ".");
        assert_eq!(got("./x.go"), ".");
        assert_eq!(got("/a/x.go"), "/a");
        assert_eq!(got("//a/x.go"), "//a");
        assert_eq!(got("///a/x.go"), "/a");
        assert_eq!(got("a/b/"), "a");
        assert_eq!(got("../a/x.go"), "../a");
        assert_eq!(got(""), ".");
    }

    #[test]
    fn no_ecosystem_gives_no_test_command() {
        assert_eq!(
            test_command(Path::new("/w"), &["a.txt".to_owned()], None, None),
            None
        );
    }

    #[test]
    fn a_cargo_check_is_addressed_to_the_worktree() {
        let cmd = test_command(
            Path::new("/w"),
            &[],
            Some(2),
            Some("cargo test --workspace --no-run"),
        );
        // Path::join writes the platform separator, and shlex_quote quotes a backslash.
        let manifest = if cfg!(windows) {
            r"'/w\Cargo.toml'"
        } else {
            "/w/Cargo.toml"
        };
        assert_eq!(
            cmd,
            Some(format!(
                "cargo test --manifest-path {manifest} --workspace --no-run -j 2"
            ))
        );
    }

    #[test]
    fn a_block_keeps_deeper_lines_and_fences() {
        let lines = ["- a", "  - b", "  ```", "x", "  ```", "", "- c"];
        assert_eq!(block(&lines, 0), ["- a", "  - b", "  ```", "x", "  ```"]);
    }

    #[test]
    fn the_wave_section_stops_at_a_peer_heading() {
        let lines = [
            "# T",
            "## Contract wave",
            "body",
            "### sub",
            "more",
            "## Next",
            "no",
        ];
        assert_eq!(
            wave_section(&lines),
            ["## Contract wave", "body", "### sub", "more"]
        );
    }

    #[test]
    fn a_table_row_is_a_contract() {
        let lines = ["| C-001 | thing |", "| C-002 | other |"];
        assert_eq!(
            contracts(&lines, &["C-002".to_owned()]),
            ["| C-002 | other |"]
        );
    }
}
