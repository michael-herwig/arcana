//! Grep gate for the Python call sites: no tracked file in shipped scope may
//! name a Python spine script outside the exclusion constant. Scope is the
//! tracked files under `hex/`, plus `CLAUDE.md` and `taskfiles/hex.taskfile.yml`.

use std::path::{Path, PathBuf};
use std::process::Command;

use regex::Regex;

/// A line matching this is a call site of the Python spine.
const CALL_SITE: &str = r"hex\.py|retro\.py|guard\.py|hexstate\.py|hexlib/";

/// Path prefixes whose files are never scanned: unshipped dev tooling and
/// the changelog (history).
const EXCLUDED_PREFIXES: &[&str] = &["hex/tests/", "hex/evals/", "hex/CHANGELOG.md"];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|error| panic!("the repository root resolves: {error}"))
}

/// Tracked files in the gate scope, relative to the root, sorted.
fn scoped_files(root: &Path) -> Vec<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z"])
        .output()
        .unwrap_or_else(|error| panic!("git starts: {error}"));
    assert!(out.status.success(), "git ls-files fails");
    let mut files: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|path| {
            *path == "CLAUDE.md"
                || *path == "taskfiles/hex.taskfile.yml"
                || path.starts_with("hex/")
        })
        .map(str::to_owned)
        .collect();
    files.sort();
    files
}

fn excluded(path: &str, _line: &str) -> bool {
    EXCLUDED_PREFIXES
        .iter()
        .any(|prefix| path.starts_with(prefix))
}

fn call_site_pattern() -> Regex {
    Regex::new(CALL_SITE).unwrap_or_else(|error| panic!("the pattern builds: {error}"))
}

/// The `path:line: text` of every line of `text` that names a Python spine script outside the exclusions.
fn text_hits(path: &str, text: &str) -> Vec<String> {
    let pattern = call_site_pattern();
    text.lines()
        .enumerate()
        .filter(|(_, line)| pattern.is_match(line) && !excluded(path, line))
        .map(|(index, line)| format!("{path}:{}: {}", index + 1, line.trim()))
        .collect()
}

/// Every `path:line: text` that still names a Python spine script.
fn call_sites(root: &Path) -> Vec<String> {
    let mut hits = Vec::new();
    for path in scoped_files(root) {
        // A tracked file deleted in the work tree, or one that is not text, has no call site.
        let Ok(text) = std::fs::read_to_string(root.join(&path)) else {
            continue;
        };
        hits.extend(text_hits(&path, &text));
    }
    hits
}

#[test]
fn no_python_call_site_outside_the_exclusions() {
    let hits = call_sites(&repo_root());
    assert!(
        hits.is_empty(),
        "{} call site(s) of the Python spine remain:\n{}",
        hits.len(),
        hits.join("\n")
    );
}

#[test]
fn the_exclusions_hide_only_what_they_name() {
    assert!(excluded("hex/tests/test_doctor.py", "hex.py doctor"));
    assert!(!excluded("hex/hex-core/scripts/hexlib/goal.py", "hexlib/"));
    assert_eq!(
        EXCLUDED_PREFIXES,
        ["hex/tests/", "hex/evals/", "hex/CHANGELOG.md"]
    );
    assert!(!excluded(
        "taskfiles/hex.taskfile.yml",
        "- python3 hex.py selftest"
    ));
    assert!(!excluded(
        "hex/agents/hex-builder.md",
        "# Generated from a.md by hex.py agents render; edit the source."
    ));
    assert!(!excluded(
        "taskfiles/hex.taskfile.yml",
        "- python3 hex.py kb lint"
    ));
    assert!(!excluded(
        "hex/agents/hex-reviewer.md",
        "from `hex.py review partition`"
    ));
    assert!(!excluded(
        "hex/hex-core/references/protocol.md",
        "hex.py selftest"
    ));
}

#[test]
fn every_alternative_of_the_pattern_matches_a_call_line() {
    let pattern = call_site_pattern();
    for line in [
        "python3 scripts/hex.py status",
        "python3 scripts/retro.py capture",
        "run guard.py first",
        "import hexstate.py helper",
        "from hexlib/goal import x",
    ] {
        assert!(pattern.is_match(line), "{line}");
    }
    for line in ["hex status", "hexagon.pyramid", "a retro capture"] {
        assert!(!pattern.is_match(line), "{line}");
    }
}

#[test]
fn a_hit_is_reported_as_path_line_text_and_an_exclusion_hides_it() {
    let text = "clean\n  run hex.py status  \nclean";
    assert_eq!(
        text_hits("hex/hex-core/references/x.md", text),
        ["hex/hex-core/references/x.md:2: run hex.py status"]
    );
    assert_eq!(text_hits("hex/tests/test_x.py", text), Vec::<String>::new());
}

#[test]
fn the_scan_covers_the_known_files() {
    let files = scoped_files(&repo_root());
    for known in ["hex/DESIGN.md", "CLAUDE.md", "taskfiles/hex.taskfile.yml"] {
        assert!(
            files.iter().any(|path| path == known),
            "{known} is not scanned"
        );
    }
}
